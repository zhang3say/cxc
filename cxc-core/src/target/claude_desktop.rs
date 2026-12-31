use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::agent::{AgentKind, ClaudeAuthMode};
use crate::config::Env;
use crate::detect::ManagedState;
use crate::protocol::Protocol;

use super::{
    AgentAdapter, ApplyPreview, PreviewChange, PreviewFile, ProxySlotView, TargetError, mask_secret,
};

pub const HKCU_CLAUDE_POLICY_PATH: &str = r"HKCU\SOFTWARE\Policies\Claude";
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub const HKLM_CLAUDE_POLICY_PATH: &str = r"HKLM\SOFTWARE\Policies\Claude";

const MANAGED_KEYS: [&str; 6] = [
    "inferenceProvider",
    "inferenceGatewayBaseUrl",
    "inferenceGatewayApiKey",
    "inferenceGatewayAuthScheme",
    "inferenceCredentialKind",
    "inferenceModels",
];

const ALLOWED_MAX_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistrySnapshot {
    pub hklm_has_values: bool,
    pub hkcu_values: BTreeMap<String, String>,
}

pub trait RegistryStore {
    fn read_snapshot(&self) -> Result<RegistrySnapshot, TargetError>;
    fn write_hkcu_values(&self, values: &[(String, String)]) -> Result<(), TargetError>;
    fn delete_hkcu_values(&self, names: &[&str]) -> Result<(), TargetError>;
}

pub struct SystemRegistryStore;

#[cfg(target_os = "windows")]
mod win_reg {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type HKEY = isize;
    type LSTATUS = i32;
    type DWORD = u32;

    const HKEY_CURRENT_USER: HKEY = 0x80000001u32 as isize;
    const HKEY_LOCAL_MACHINE: HKEY = 0x80000002u32 as isize;
    const KEY_READ: DWORD = 0x20019;
    const KEY_WRITE: DWORD = 0x20006;
    const REG_SZ: DWORD = 1;
    const ERROR_SUCCESS: LSTATUS = 0;
    const ERROR_FILE_NOT_FOUND: LSTATUS = 2;

    const SUBKEY: &str = r"SOFTWARE\Policies\Claude";

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: HKEY,
            subkey: *const u16,
            options: DWORD,
            sam: DWORD,
            result: *mut HKEY,
        ) -> LSTATUS;
        fn RegCreateKeyExW(
            hkey: HKEY,
            subkey: *const u16,
            reserved: DWORD,
            class: *mut u16,
            options: DWORD,
            sam: DWORD,
            security: *const core::ffi::c_void,
            result: *mut HKEY,
            disposition: *mut DWORD,
        ) -> LSTATUS;
        fn RegQueryValueExW(
            hkey: HKEY,
            value_name: *const u16,
            reserved: *const DWORD,
            value_type: *mut DWORD,
            data: *mut u8,
            data_len: *mut DWORD,
        ) -> LSTATUS;
        fn RegSetValueExW(
            hkey: HKEY,
            value_name: *const u16,
            reserved: DWORD,
            value_type: DWORD,
            data: *const u8,
            data_len: DWORD,
        ) -> LSTATUS;
        fn RegDeleteValueW(hkey: HKEY, value_name: *const u16) -> LSTATUS;
        fn RegDeleteKeyW(hkey: HKEY, subkey: *const u16) -> LSTATUS;
        fn RegQueryInfoKeyW(
            hkey: HKEY,
            class: *mut u16,
            class_len: *mut DWORD,
            reserved: *const DWORD,
            subkeys: *mut DWORD,
            max_subkey_len: *mut DWORD,
            max_class_len: *mut DWORD,
            values: *mut DWORD,
            max_value_name_len: *mut DWORD,
            max_value_len: *mut DWORD,
            security_desc: *mut DWORD,
            last_write_time: *mut core::ffi::c_void,
        ) -> LSTATUS;
        fn RegCloseKey(hkey: HKEY) -> LSTATUS;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn query_string_value(hkey: HKEY, name: &str) -> Option<String> {
        let wide_name = to_wide_null(name);
        let mut value_type: DWORD = 0;
        let mut byte_len: DWORD = 0;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                wide_name.as_ptr(),
                ptr::null(),
                &mut value_type,
                ptr::null_mut(),
                &mut byte_len,
            )
        };
        if status != ERROR_SUCCESS || value_type != REG_SZ || byte_len == 0 {
            return None;
        }
        let u16_len = (byte_len as usize).div_ceil(2);
        let mut buf = vec![0u16; u16_len];
        let mut actual_bytes = (u16_len * 2) as DWORD;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                wide_name.as_ptr(),
                ptr::null(),
                &mut value_type,
                buf.as_mut_ptr().cast::<u8>(),
                &mut actual_bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let units = (actual_bytes as usize) / 2;
        let slice = &buf[..units.min(buf.len())];
        let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
        Some(String::from_utf16_lossy(trimmed))
    }

    pub(super) fn read_snapshot() -> Result<RegistrySnapshot, TargetError> {
        let subkey = to_wide_null(SUBKEY);

        let mut hklm_has_values = false;
        let mut hklm_key: HKEY = 0;
        if unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                0,
                KEY_READ,
                &mut hklm_key,
            )
        } == ERROR_SUCCESS
        {
            let mut subkeys: DWORD = 0;
            let mut values: DWORD = 0;
            let info_status = unsafe {
                RegQueryInfoKeyW(
                    hklm_key,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                    &mut subkeys,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut values,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            unsafe {
                RegCloseKey(hklm_key);
            }
            if info_status == ERROR_SUCCESS && values > 0 {
                hklm_has_values = true;
            }
        }

        let mut hkcu_values = BTreeMap::new();
        let mut hkcu_key: HKEY = 0;
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_READ,
                &mut hkcu_key,
            )
        };
        if status == ERROR_SUCCESS {
            for &name in &MANAGED_KEYS {
                if let Some(val) = query_string_value(hkcu_key, name) {
                    hkcu_values.insert(name.to_string(), val);
                }
            }
            unsafe {
                RegCloseKey(hkcu_key);
            }
        } else if status != ERROR_FILE_NOT_FOUND {
            return Err(TargetError::ParseError(format!(
                "读取 {HKCU_CLAUDE_POLICY_PATH} 失败（Win32 错误码 {status}）"
            )));
        }

        Ok(RegistrySnapshot {
            hklm_has_values,
            hkcu_values,
        })
    }

    pub(super) fn write_hkcu_values(values: &[(String, String)]) -> Result<(), TargetError> {
        let subkey = to_wide_null(SUBKEY);
        let mut hkey: HKEY = 0;
        let mut disposition: DWORD = 0;
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null_mut(),
                0,
                KEY_WRITE,
                ptr::null(),
                &mut hkey,
                &mut disposition,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(TargetError::ParseError(format!(
                "打开或创建 {HKCU_CLAUDE_POLICY_PATH} 失败（Win32 错误码 {status}）"
            )));
        }

        for (name, value) in values {
            let wide_name = to_wide_null(name);
            let wide_val = to_wide_null(value);
            let byte_len = (wide_val.len() * 2) as DWORD;
            let write_status = unsafe {
                RegSetValueExW(
                    hkey,
                    wide_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_val.as_ptr().cast::<u8>(),
                    byte_len,
                )
            };
            if write_status != ERROR_SUCCESS {
                unsafe {
                    RegCloseKey(hkey);
                }
                return Err(TargetError::ParseError(format!(
                    "写入注册表值 {name} 失败（Win32 错误码 {write_status}）"
                )));
            }
        }

        unsafe {
            RegCloseKey(hkey);
        }
        Ok(())
    }

    pub(super) fn delete_hkcu_values(names: &[&str]) -> Result<(), TargetError> {
        let subkey = to_wide_null(SUBKEY);
        let mut hkey: HKEY = 0;
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_READ | KEY_WRITE,
                &mut hkey,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if status != ERROR_SUCCESS {
            return Err(TargetError::ParseError(format!(
                "打开 {HKCU_CLAUDE_POLICY_PATH} 失败（Win32 错误码 {status}）"
            )));
        }

        for name in names {
            let wide_name = to_wide_null(name);
            let del_status = unsafe { RegDeleteValueW(hkey, wide_name.as_ptr()) };
            if del_status != ERROR_SUCCESS && del_status != ERROR_FILE_NOT_FOUND {
                unsafe {
                    RegCloseKey(hkey);
                }
                return Err(TargetError::ParseError(format!(
                    "删除注册表值 {name} 失败（Win32 错误码 {del_status}）"
                )));
            }
        }

        let mut remaining_subkeys: DWORD = 0;
        let mut remaining_values: DWORD = 0;
        let info_status = unsafe {
            RegQueryInfoKeyW(
                hkey,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
                &mut remaining_subkeys,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut remaining_values,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if info_status == ERROR_SUCCESS && remaining_subkeys == 0 && remaining_values == 0 {
            let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, subkey.as_ptr()) };
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod wsl_reg {
    use super::*;
    use base64::Engine;

    const PS_BIN: &str = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";

    fn run_powershell(script: &str) -> Result<String, TargetError> {
        let exe = if Path::new(PS_BIN).exists() {
            PS_BIN
        } else {
            "powershell.exe"
        };
        let utf16_bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = base64::engine::general_purpose::STANDARD.encode(utf16_bytes);
        let output = crate::process::command(exe)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                &encoded,
            ])
            .output()
            .map_err(|err| TargetError::ParseError(format!("调用 PowerShell 失败: {err}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(TargetError::ParseError(format!(
                "PowerShell 操作注册表失败: {stderr}"
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub(super) fn read_snapshot() -> Result<RegistrySnapshot, TargetError> {
        let keys_json = serde_json::to_string(&MANAGED_KEYS).unwrap_or_else(|_| "[]".to_string());
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
$hklmPath = 'Registry::{HKLM_CLAUDE_POLICY_PATH}'
$hkcuPath = 'Registry::{HKCU_CLAUDE_POLICY_PATH}'
$hklmHas = $false
if (Test-Path $hklmPath) {{
  $k = Get-Item -LiteralPath $hklmPath
  if ($k.ValueCount -gt 0) {{ $hklmHas = $true }}
}}
$vals = @{{}}
$keys = ConvertFrom-Json '{keys_json}'
if (Test-Path $hkcuPath) {{
  $p = Get-ItemProperty -LiteralPath $hkcuPath
  foreach ($name in $keys) {{
    $prop = $p.PSObject.Properties[$name]
    if ($null -ne $prop -and $null -ne $prop.Value) {{
      $vals[$name] = [string]$prop.Value
    }}
  }}
}}
@{{ hklm_has_values = $hklmHas; hkcu_values = $vals }} | ConvertTo-Json -Compress -Depth 4
"#
        );
        let stdout = run_powershell(&script)?;
        if stdout.is_empty() {
            return Ok(RegistrySnapshot::default());
        }
        let parsed: Value = serde_json::from_str(&stdout).map_err(|err| {
            TargetError::ParseError(format!("解析 Claude Desktop 注册表快照失败: {err}"))
        })?;
        let hklm_has_values = parsed
            .get("hklm_has_values")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut hkcu_values = BTreeMap::new();
        if let Some(obj) = parsed.get("hkcu_values").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    hkcu_values.insert(k.clone(), s.to_string());
                }
            }
        }
        Ok(RegistrySnapshot {
            hklm_has_values,
            hkcu_values,
        })
    }

    pub(super) fn write_hkcu_values(values: &[(String, String)]) -> Result<(), TargetError> {
        let payload_json = serde_json::to_string(
            &values
                .iter()
                .map(|(k, v)| json!({ "name": k, "value": v }))
                .collect::<Vec<_>>(),
        )
        .map_err(|err| TargetError::SerializeError(err.to_string()))?;
        let payload_b64 = base64::engine::general_purpose::STANDARD.encode(payload_json.as_bytes());
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
$hkcuPath = 'Registry::{HKCU_CLAUDE_POLICY_PATH}'
if (-not (Test-Path $hkcuPath)) {{
  New-Item -Path $hkcuPath -Force | Out-Null
}}
$raw = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{payload_b64}'))
$items = ConvertFrom-Json $raw
foreach ($item in $items) {{
  New-ItemProperty -LiteralPath $hkcuPath -Name $item.name -PropertyType String -Value $item.value -Force | Out-Null
}}
"#
        );
        let _ = run_powershell(&script)?;
        Ok(())
    }

    pub(super) fn delete_hkcu_values(names: &[&str]) -> Result<(), TargetError> {
        let names_json = serde_json::to_string(names).unwrap_or_else(|_| "[]".to_string());
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
$hkcuPath = 'Registry::{HKCU_CLAUDE_POLICY_PATH}'
if (-not (Test-Path $hkcuPath)) {{ exit 0 }}
$names = ConvertFrom-Json '{names_json}'
foreach ($name in $names) {{
  Remove-ItemProperty -LiteralPath $hkcuPath -Name $name -ErrorAction SilentlyContinue
}}
$k = Get-Item -LiteralPath $hkcuPath
if ($k.ValueCount -eq 0 -and $k.SubKeyCount -eq 0) {{
  Remove-Item -LiteralPath $hkcuPath -Force -ErrorAction SilentlyContinue
}}
"#
        );
        let _ = run_powershell(&script)?;
        Ok(())
    }
}

impl RegistryStore for SystemRegistryStore {
    fn read_snapshot(&self) -> Result<RegistrySnapshot, TargetError> {
        #[cfg(target_os = "windows")]
        {
            win_reg::read_snapshot()
        }
        #[cfg(target_os = "linux")]
        {
            wsl_reg::read_snapshot()
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            Err(TargetError::ParseError(
                "仅支持在 Windows 环境下自动写入 Claude Desktop 注册表策略".to_string(),
            ))
        }
    }

    fn write_hkcu_values(&self, values: &[(String, String)]) -> Result<(), TargetError> {
        #[cfg(target_os = "windows")]
        {
            win_reg::write_hkcu_values(values)
        }
        #[cfg(target_os = "linux")]
        {
            wsl_reg::write_hkcu_values(values)
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let _ = values;
            Err(TargetError::ParseError(
                "仅支持在 Windows 环境下自动写入 Claude Desktop 注册表策略".to_string(),
            ))
        }
    }

    fn delete_hkcu_values(&self, names: &[&str]) -> Result<(), TargetError> {
        #[cfg(target_os = "windows")]
        {
            win_reg::delete_hkcu_values(names)
        }
        #[cfg(target_os = "linux")]
        {
            wsl_reg::delete_hkcu_values(names)
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let _ = names;
            Err(TargetError::ParseError(
                "仅支持在 Windows 环境下自动写入 Claude Desktop 注册表策略".to_string(),
            ))
        }
    }
}

pub struct ClaudeDesktopAdapter {
    store: Box<dyn RegistryStore>,
}

impl ClaudeDesktopAdapter {
    pub fn new() -> Self {
        Self {
            store: Box::new(SystemRegistryStore),
        }
    }

    #[cfg(test)]
    fn with_store(store: Box<dyn RegistryStore>) -> Self {
        Self { store }
    }
}

impl Default for ClaudeDesktopAdapter {
    fn default() -> Self {
        Self::new()
    }
}

fn build_inference_models_json(slot: &ProxySlotView) -> Result<String, TargetError> {
    let default_id = slot.default_route.as_ref().map(|r| r.binding_id.as_str());
    let mut ordered = Vec::with_capacity(slot.routes.len());
    if let Some(id) = default_id
        && let Some(def) = slot.routes.iter().find(|r| r.binding_id == id)
    {
        ordered.push(def);
    }
    for route in &slot.routes {
        if Some(route.binding_id.as_str()) != default_id {
            ordered.push(route);
        }
    }

    let entries: Vec<Value> = ordered
        .into_iter()
        .map(|route| {
            let mut item = json!({
                "name": route.alias,
                "labelOverride": route.display_name,
            });
            if route.context_tokens == Some(1_000_000) {
                item["supports1m"] = json!(true);
                item["prefer1m"] = json!(true);
            }
            if let Some(behaves) = route
                .claude_behaves_as
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                item["behavesAs"] = json!(behaves);
            }
            if let Some(effort) = route.reasoning_effort.as_deref() {
                let lowered = effort.trim().to_ascii_lowercase();
                if ALLOWED_MAX_EFFORTS.contains(&lowered.as_str()) {
                    item["maxEffort"] = json!(lowered);
                }
            }
            item
        })
        .collect();

    serde_json::to_string(&entries).map_err(|err| TargetError::SerializeError(err.to_string()))
}

fn build_registry_entries(slot: &ProxySlotView) -> Result<Vec<(String, String)>, TargetError> {
    if slot.env != Env::Windows {
        return Err(TargetError::ParseError(
            "Claude Desktop 仅支持在 Windows 环境下接入注册表网关策略".to_string(),
        ));
    }
    let default_route = slot.default_route.as_ref().ok_or_else(|| {
        TargetError::ParseError(
            "Claude Desktop 至少需要一条已启用的模型绑定才能接入本地代理".to_string(),
        )
    })?;
    for route in &slot.routes {
        if route.protocol != Protocol::Messages {
            return Err(TargetError::ParseError(
                "Claude Desktop 仅支持 Anthropic Messages 协议".to_string(),
            ));
        }
    }

    let scheme = match default_route.claude_auth_mode.unwrap_or_default() {
        ClaudeAuthMode::AuthToken => "bearer",
        ClaudeAuthMode::ApiKey => "x-api-key",
    };
    let models_json = build_inference_models_json(slot)?;
    Ok(vec![
        ("inferenceProvider".to_string(), "gateway".to_string()),
        (
            "inferenceGatewayBaseUrl".to_string(),
            slot.claude_desktop_base_url(),
        ),
        ("inferenceGatewayApiKey".to_string(), slot.token.clone()),
        ("inferenceGatewayAuthScheme".to_string(), scheme.to_string()),
        ("inferenceCredentialKind".to_string(), "static".to_string()),
        ("inferenceModels".to_string(), models_json),
    ])
}

impl AgentAdapter for ClaudeDesktopAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::ClaudeDesktop
    }

    fn config_path(&self, _env: Env, _custom_dir: Option<&Path>) -> Result<PathBuf, TargetError> {
        Ok(PathBuf::from(HKCU_CLAUDE_POLICY_PATH))
    }

    fn apply_slot(
        &self,
        slot: &ProxySlotView,
        _custom_dir: Option<&Path>,
    ) -> Result<(), TargetError> {
        let entries = build_registry_entries(slot)?;
        let snapshot = self.store.read_snapshot()?;
        if snapshot.hklm_has_values {
            return Err(TargetError::ParseError(format!(
                "检测到机器级企业策略 {HKLM_CLAUDE_POLICY_PATH} 已有配置，系统会忽略当前用户策略 {HKCU_CLAUDE_POLICY_PATH}"
            )));
        }
        self.store.write_hkcu_values(&entries)
    }

    fn disconnect(&self, _custom_dir: Option<&Path>, env: Env) -> Result<(), TargetError> {
        if env != Env::Windows {
            return Ok(());
        }
        self.store.delete_hkcu_values(&MANAGED_KEYS)
    }

    fn inspect_slot(
        &self,
        expected: Option<&ProxySlotView>,
        _custom_dir: Option<&Path>,
        env: Env,
    ) -> (ManagedState, Option<String>, Vec<String>) {
        if env != Env::Windows {
            return (ManagedState::Disconnected, None, Vec::new());
        }
        let mut warnings = Vec::new();
        let snapshot = match self.store.read_snapshot() {
            Ok(snap) => snap,
            Err(err) => {
                if expected.is_some() {
                    return (
                        ManagedState::Drifted,
                        Some(format!("无法读取注册表策略：{err}")),
                        warnings,
                    );
                }
                return (ManagedState::Disconnected, None, warnings);
            }
        };
        if snapshot.hklm_has_values {
            warnings.push(format!(
                "检测到机器级企业策略 {HKLM_CLAUDE_POLICY_PATH} 已有配置，系统会忽略用户级 {HKCU_CLAUDE_POLICY_PATH}"
            ));
        }

        let Some(slot) = expected else {
            return (ManagedState::Disconnected, None, warnings);
        };
        if snapshot.hklm_has_values {
            return (
                ManagedState::Drifted,
                Some("HKLM 机器级策略优先于 HKCU，CXC 策略未生效".to_string()),
                warnings,
            );
        }
        let Ok(expected_entries) = build_registry_entries(slot) else {
            return (
                ManagedState::Drifted,
                Some("当前槽位配置无效，无法核对注册表".to_string()),
                warnings,
            );
        };

        for (key, want) in expected_entries {
            let got = snapshot
                .hkcu_values
                .get(&key)
                .map(String::as_str)
                .unwrap_or("");
            if got != want {
                let reason = match key.as_str() {
                    "inferenceGatewayApiKey" => "注册表中的本地代理令牌不匹配".to_string(),
                    "inferenceModels" => {
                        "inferenceModels 模型列表或默认顺序与 CXC 不一致".to_string()
                    }
                    _ => format!("{key} 已变更为 \"{got}\""),
                };
                return (ManagedState::Drifted, Some(reason), warnings);
            }
        }
        (ManagedState::Active, None, warnings)
    }

    fn preview_slot(
        &self,
        slot: &ProxySlotView,
        _custom_dir: Option<&Path>,
    ) -> Result<ApplyPreview, TargetError> {
        let entries = build_registry_entries(slot)?;
        let changes = entries
            .into_iter()
            .map(|(key, value)| PreviewChange {
                value: if key == "inferenceGatewayApiKey" {
                    mask_secret(&value)
                } else {
                    value
                },
                key,
            })
            .collect();
        let notes = vec![
            "修改后需完全退出并重启 Claude Desktop 生效。".to_string(),
            "启用第三方网关模式后，Claude（Chat/Tasks）与 Code 标签页都会走本地代理，并跳过官方 claude.ai 账号登录；断开还原即可恢复。".to_string(),
        ];
        Ok(ApplyPreview {
            files: vec![PreviewFile {
                path: HKCU_CLAUDE_POLICY_PATH.to_string(),
                exists: self
                    .store
                    .read_snapshot()
                    .is_ok_and(|s| !s.hkcu_values.is_empty()),
                changes,
            }],
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::ProxyRouteView;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct InMemoryRegistryStore {
        state: Arc<Mutex<RegistrySnapshot>>,
    }

    impl RegistryStore for InMemoryRegistryStore {
        fn read_snapshot(&self) -> Result<RegistrySnapshot, TargetError> {
            Ok(self.state.lock().unwrap().clone())
        }

        fn write_hkcu_values(&self, values: &[(String, String)]) -> Result<(), TargetError> {
            let mut guard = self.state.lock().unwrap();
            for (k, v) in values {
                guard.hkcu_values.insert(k.clone(), v.clone());
            }
            Ok(())
        }

        fn delete_hkcu_values(&self, names: &[&str]) -> Result<(), TargetError> {
            let mut guard = self.state.lock().unwrap();
            for name in names {
                guard.hkcu_values.remove(*name);
            }
            Ok(())
        }
    }

    fn sample_slot() -> ProxySlotView {
        let r1 = ProxyRouteView {
            binding_id: "d1".to_string(),
            alias: "relay-a/claude-sonnet-4-6".to_string(),
            display_name: "claude-sonnet-4-6 (Relay A)".to_string(),
            protocol: Protocol::Messages,
            reasoning_effort: Some("high".to_string()),
            supported_reasoning_efforts: None,
            plan_reasoning_effort: None,
            context_tokens: Some(1_000_000),
            compact_ratio: None,
            compact_token_limit: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: Some(ClaudeAuthMode::AuthToken),
            claude_behaves_as: Some("claude-sonnet-4-6".to_string()),
            grok_web_search: None,
        };
        let r2 = ProxyRouteView {
            binding_id: "d2".to_string(),
            alias: "relay-b/claude-opus-4-6".to_string(),
            display_name: "claude-opus-4-6 (Relay B)".to_string(),
            protocol: Protocol::Messages,
            reasoning_effort: Some("max".to_string()),
            supported_reasoning_efforts: None,
            plan_reasoning_effort: None,
            context_tokens: None,
            compact_ratio: None,
            compact_token_limit: None,
            claude_models: None,
            claude_lock_effort_env: None,
            claude_auth_mode: None,
            claude_behaves_as: None,
            grok_web_search: None,
        };
        ProxySlotView {
            kind: AgentKind::ClaudeDesktop,
            env: Env::Windows,
            port: 52033,
            token: "cxc_local_desktop_tok".to_string(),
            default_route: Some(r2.clone()),
            routes: vec![r1, r2],
            antigravity_wire_protocol: None,
        }
    }

    #[test]
    fn applies_previews_inspects_and_disconnects_cleanly() {
        let store = InMemoryRegistryStore::default();
        store
            .state
            .lock()
            .unwrap()
            .hkcu_values
            .insert("unrelatedKey".to_string(), "keep-me".to_string());
        let adapter = ClaudeDesktopAdapter::with_store(Box::new(store.clone()));
        let slot = sample_slot();

        let preview = adapter.preview_slot(&slot, None).unwrap();
        assert!(!format!("{preview:?}").contains("cxc_local_desktop_tok"));
        assert_eq!(preview.files[0].path, HKCU_CLAUDE_POLICY_PATH);

        adapter.apply_slot(&slot, None).unwrap();
        let snap = store.read_snapshot().unwrap();
        assert_eq!(snap.hkcu_values["inferenceProvider"], "gateway");
        assert_eq!(
            snap.hkcu_values["inferenceGatewayBaseUrl"],
            "http://127.0.0.1:52033/a/claude_desktop/windows"
        );
        assert_eq!(
            snap.hkcu_values["inferenceGatewayApiKey"],
            "cxc_local_desktop_tok"
        );
        assert_eq!(snap.hkcu_values["inferenceGatewayAuthScheme"], "bearer");
        assert_eq!(snap.hkcu_values["inferenceCredentialKind"], "static");

        let models: Value = serde_json::from_str(&snap.hkcu_values["inferenceModels"]).unwrap();
        let arr = models.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        // default_route (d2) 必须排在第一位
        assert_eq!(arr[0]["name"], "relay-b/claude-opus-4-6");
        assert_eq!(arr[0]["maxEffort"], "max");
        assert_eq!(arr[1]["name"], "relay-a/claude-sonnet-4-6");
        assert_eq!(arr[1]["supports1m"], true);
        assert_eq!(arr[1]["prefer1m"], true);
        assert_eq!(arr[1]["behavesAs"], "claude-sonnet-4-6");
        assert_eq!(arr[1]["maxEffort"], "high");

        let (state, reason, warnings) = adapter.inspect_slot(Some(&slot), None, Env::Windows);
        assert_eq!(state, ManagedState::Active, "reason: {reason:?}");
        assert!(warnings.is_empty());

        // URL 变更触发漂移检测
        store.state.lock().unwrap().hkcu_values.insert(
            "inferenceGatewayBaseUrl".to_string(),
            "http://127.0.0.1:59999/a/claude_desktop/windows".to_string(),
        );
        assert_eq!(
            adapter.inspect_slot(Some(&slot), None, Env::Windows).0,
            ManagedState::Drifted
        );

        // 断开仅删托管键值，保留无关键值
        adapter.disconnect(None, Env::Windows).unwrap();
        let after = store.read_snapshot().unwrap();
        assert_eq!(
            after.hkcu_values.get("unrelatedKey").map(String::as_str),
            Some("keep-me")
        );
        assert!(!after.hkcu_values.contains_key("inferenceProvider"));
        assert!(!after.hkcu_values.contains_key("inferenceModels"));
    }

    #[test]
    fn rejects_apply_and_warns_when_hklm_policy_exists() {
        let store = InMemoryRegistryStore::default();
        store.state.lock().unwrap().hklm_has_values = true;
        let adapter = ClaudeDesktopAdapter::with_store(Box::new(store));
        let slot = sample_slot();

        assert!(adapter.apply_slot(&slot, None).is_err());
        let (state, _, warnings) = adapter.inspect_slot(Some(&slot), None, Env::Windows);
        assert_eq!(state, ManagedState::Drifted);
        assert!(!warnings.is_empty());
        assert!(warnings[0].contains("HKLM"));
    }
}
