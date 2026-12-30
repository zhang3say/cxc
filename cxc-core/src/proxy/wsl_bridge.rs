use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio::task::JoinHandle;

/// 单帧最大载荷上限（4 MiB），防止异常流导致内存飙升。
pub const MAX_FRAME_PAYLOAD: usize = 4 * 1024 * 1024;
/// 帧头固定长度：`[channel_id: u32 BE][kind: u8][len: u32 BE]`。
pub const FRAME_HEADER_LEN: usize = 9;
/// TCP 读缓冲分块大小（64 KiB）。
const READ_CHUNK_SIZE: usize = 64 * 1024;

/// Windows ↔ WSL 回环连通状态（不含敏感信息）。
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WslBridgeStatus {
    /// 非 Windows 宿主或当前未检测到可用 WSL。
    NotApplicable,
    /// WSL Mirrored 模式，已确认回环命中同一 `instance_id`。
    DirectMirrored,
    /// WSL NAT 模式，已通过 `wsl.exe` stdio 多路复用桥接到 WSL 回环。
    Bridged { distro: String },
    /// 无法建立 WSL 回环连通，附带可操作中文原因。
    Unavailable { reason: String },
}

/// 二进制多路复用帧类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    Open = 1,
    Data = 2,
    Close = 3,
}

impl FrameKind {
    pub fn from_byte(raw: u8) -> Result<Self, FrameError> {
        match raw {
            1 => Ok(FrameKind::Open),
            2 => Ok(FrameKind::Data),
            3 => Ok(FrameKind::Close),
            other => Err(FrameError::UnknownKind(other)),
        }
    }
}

/// 单个多路复用帧。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub channel_id: u32,
    pub kind: FrameKind,
    pub payload: Vec<u8>,
}

/// 帧编解码错误。
#[derive(Error, Debug)]
pub enum FrameError {
    #[error("帧数据被意外截断")]
    Truncated,
    #[error("未知帧类型：{0}")]
    UnknownKind(u8),
    #[error("帧载荷超过上限：{0} 字节")]
    PayloadTooLarge(usize),
    #[error("读写帧失败：{0}")]
    Io(#[from] std::io::Error),
}

/// 将一帧按大端头格式写入异步输出流并立即 flush。
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &Frame,
) -> Result<(), FrameError> {
    if frame.payload.len() > MAX_FRAME_PAYLOAD {
        return Err(FrameError::PayloadTooLarge(frame.payload.len()));
    }
    let mut header = [0u8; FRAME_HEADER_LEN];
    header[0..4].copy_from_slice(&frame.channel_id.to_be_bytes());
    header[4] = frame.kind as u8;
    header[5..9].copy_from_slice(&(frame.payload.len() as u32).to_be_bytes());
    writer.write_all(&header).await?;
    if !frame.payload.is_empty() {
        writer.write_all(&frame.payload).await?;
    }
    writer.flush().await?;
    Ok(())
}

/// 从异步输入流读取一帧；在帧边界遇到正常 EOF 时返回 `Ok(None)`。
pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Option<Frame>, FrameError> {
    let mut header = [0u8; FRAME_HEADER_LEN];
    let mut filled = 0;
    while filled < FRAME_HEADER_LEN {
        let n = reader.read(&mut header[filled..]).await?;
        if n == 0 {
            if filled == 0 {
                return Ok(None);
            }
            return Err(FrameError::Truncated);
        }
        filled += n;
    }

    let channel_id = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
    let kind = FrameKind::from_byte(header[4])?;
    let payload_len = u32::from_be_bytes([header[5], header[6], header[7], header[8]]) as usize;
    if payload_len > MAX_FRAME_PAYLOAD {
        return Err(FrameError::PayloadTooLarge(payload_len));
    }

    let mut payload = vec![0u8; payload_len];
    if payload_len > 0
        && let Err(err) = reader.read_exact(&mut payload).await
    {
        if err.kind() == std::io::ErrorKind::UnexpectedEof {
            return Err(FrameError::Truncated);
        }
        return Err(FrameError::Io(err));
    }

    Ok(Some(Frame {
        channel_id,
        kind,
        payload,
    }))
}

/// 宿主侧通用 stdio 多路复用转发器：将帧流拆解为对本机 `127.0.0.1:<target_port>` 的并发 TCP 连接。
pub async fn run_host_multiplexer<R, W>(
    mut reader: R,
    mut writer: W,
    target_port: u16,
    mut shutdown_rx: oneshot::Receiver<()>,
) where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, mut out_rx) = mpsc::channel::<Frame>(128);
    let writer_task = tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            if write_frame(&mut writer, &frame).await.is_err() {
                break;
            }
        }
    });

    let mut channels: HashMap<u32, mpsc::Sender<Vec<u8>>> = HashMap::new();

    loop {
        let next = tokio::select! {
            _ = &mut shutdown_rx => break,
            frame = read_frame(&mut reader) => frame,
        };

        let Ok(Some(frame)) = next else {
            break;
        };

        // 保留 channel_id == 0 作为就绪握手帧，主循环直接忽略。
        if frame.channel_id == 0 {
            continue;
        }

        match frame.kind {
            FrameKind::Open => {
                let ch = frame.channel_id;
                channels.remove(&ch);
                let out_tx_clone = out_tx.clone();
                let (ch_tx, mut ch_rx) = mpsc::channel::<Vec<u8>>(64);
                channels.insert(ch, ch_tx);

                tokio::spawn(async move {
                    let Ok(stream) = TcpStream::connect(("127.0.0.1", target_port)).await else {
                        let _ = out_tx_clone
                            .send(Frame {
                                channel_id: ch,
                                kind: FrameKind::Close,
                                payload: Vec::new(),
                            })
                            .await;
                        return;
                    };
                    let _ = stream.set_nodelay(true);
                    let (mut tcp_read, mut tcp_write) = stream.into_split();

                    let write_task = tokio::spawn(async move {
                        while let Some(chunk) = ch_rx.recv().await {
                            if tcp_write.write_all(&chunk).await.is_err() {
                                break;
                            }
                        }
                        let _ = tcp_write.shutdown().await;
                    });

                    let mut buf = vec![0u8; READ_CHUNK_SIZE];
                    loop {
                        match tcp_read.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if out_tx_clone
                                    .send(Frame {
                                        channel_id: ch,
                                        kind: FrameKind::Data,
                                        payload: buf[..n].to_vec(),
                                    })
                                    .await
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                    }

                    write_task.abort();
                    let _ = out_tx_clone
                        .send(Frame {
                            channel_id: ch,
                            kind: FrameKind::Close,
                            payload: Vec::new(),
                        })
                        .await;
                });
            }
            FrameKind::Data => {
                let ch = frame.channel_id;
                let closed = match channels.get(&ch) {
                    Some(tx) => tx.send(frame.payload).await.is_err(),
                    None => true,
                };
                if closed {
                    channels.remove(&ch);
                    let _ = out_tx
                        .send(Frame {
                            channel_id: ch,
                            kind: FrameKind::Close,
                            payload: Vec::new(),
                        })
                        .await;
                }
            }
            FrameKind::Close => {
                channels.remove(&frame.channel_id);
            }
        }
    }

    channels.clear();
    drop(out_tx);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), writer_task).await;
}

/// 内嵌于 WSL 内执行的轻量 Python 3 asyncio 回环转发脚本（仅绑定 `127.0.0.1:<port>`，stdin EOF 自动退出）。
#[cfg(any(target_os = "windows", test))]
const WSL_BRIDGE_PY: &str = r#"
import asyncio, struct, sys, threading

HDR = struct.Struct('>IBI')
MAX_PAYLOAD = 4 * 1024 * 1024

async def main(port: int):
    loop = asyncio.get_running_loop()
    out_lock = threading.Lock()
    stdin_buf = sys.stdin.buffer
    stdout_buf = sys.stdout.buffer

    def send_frame(ch: int, kind: int, payload: bytes = b''):
        with out_lock:
            stdout_buf.write(HDR.pack(ch, kind, len(payload)))
            if payload:
                stdout_buf.write(payload)
            stdout_buf.flush()

    conns: dict[int, asyncio.StreamWriter] = {}
    next_id = 0
    stop_event = asyncio.Event()

    async def handle_client(reader: asyncio.StreamReader, writer: asyncio.StreamWriter):
        nonlocal next_id
        next_id += 1
        ch = next_id
        conns[ch] = writer
        try:
            send_frame(ch, 1)
            while True:
                data = await reader.read(65536)
                if not data:
                    break
                send_frame(ch, 2, data)
        except Exception:
            pass
        finally:
            conns.pop(ch, None)
            try:
                send_frame(ch, 3)
            except Exception:
                pass
            try:
                writer.close()
                await writer.wait_closed()
            except Exception:
                pass

    def read_exact(n: int):
        buf = bytearray()
        while len(buf) < n:
            chunk = stdin_buf.read(n - len(buf))
            if not chunk:
                return None if not buf else b''
            buf.extend(chunk)
        return bytes(buf)

    def stdin_loop():
        try:
            while True:
                hdr = read_exact(HDR.size)
                if not hdr:
                    break
                ch, kind, length = HDR.unpack(hdr)
                if length > MAX_PAYLOAD:
                    break
                payload = read_exact(length) if length else b''
                if payload is None or (length and not payload):
                    break
                if kind == 2:
                    w = conns.get(ch)
                    if w is not None:
                        def _write(writer=w, data=payload):
                            try:
                                writer.write(data)
                            except Exception:
                                pass
                        loop.call_soon_threadsafe(_write)
                elif kind == 3:
                    w = conns.pop(ch, None)
                    if w is not None:
                        def _close(writer=w):
                            try:
                                writer.close()
                            except Exception:
                                pass
                        loop.call_soon_threadsafe(_close)
        except Exception:
            pass
        finally:
            loop.call_soon_threadsafe(stop_event.set)

    server = await asyncio.start_server(handle_client, host='127.0.0.1', port=port)
    send_frame(0, 1)
    threading.Thread(target=stdin_loop, daemon=True).start()
    await stop_event.wait()
    server.close()
    for w in list(conns.values()):
        try:
            w.close()
        except Exception:
            pass
    await server.wait_closed()

if __name__ == '__main__':
    asyncio.run(main(int(sys.argv[1])))
"#;

struct RunningBridge {
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    child: Option<tokio::process::Child>,
}

struct BridgeInner {
    status: WslBridgeStatus,
    running: Option<RunningBridge>,
}

/// Windows ↔ WSL 回环探测与桥接管理器。
pub struct WslBridgeManager {
    inner: Mutex<BridgeInner>,
}

impl Default for WslBridgeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WslBridgeManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(BridgeInner {
                status: WslBridgeStatus::NotApplicable,
                running: None,
            }),
        }
    }

    pub async fn status(&self) -> WslBridgeStatus {
        self.inner.lock().await.status.clone()
    }

    /// 优雅停止运行中的 WSL 桥接任务并回收子进程。
    pub async fn stop(&self) {
        let running = self.inner.lock().await.running.take();
        if let Some(mut r) = running {
            if let Some(tx) = r.shutdown_tx.take() {
                let _ = tx.send(());
            }
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), &mut r.task).await;
            if let Some(mut child) = r.child.take() {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }
    }

    /// 按当前宿主代理端口与 `instance_id` 执行 WSL 回环探测，必要时在 NAT 模式下启动 stdio 转发桥。
    pub async fn sync(
        &self,
        port: u16,
        instance_id: &str,
        auto_start_bridge: bool,
    ) -> WslBridgeStatus {
        self.stop().await;

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (port, instance_id, auto_start_bridge);
            let status = WslBridgeStatus::NotApplicable;
            self.inner.lock().await.status = status.clone();
            status
        }

        #[cfg(target_os = "windows")]
        {
            let (status, running) = sync_windows_wsl(port, instance_id, auto_start_bridge).await;
            let mut inner = self.inner.lock().await;
            inner.status = status.clone();
            inner.running = running;
            status
        }
    }
}

impl Drop for WslBridgeManager {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.try_lock()
            && let Some(mut running) = inner.running.take()
        {
            if let Some(tx) = running.shutdown_tx.take() {
                let _ = tx.send(());
            }
            running.task.abort();
            if let Some(mut child) = running.child.take() {
                let _ = child.start_kill();
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn wsl_tokio_command() -> tokio::process::Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = tokio::process::Command::new("wsl.exe");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(target_os = "windows")]
async fn sync_windows_wsl(
    port: u16,
    instance_id: &str,
    auto_start_bridge: bool,
) -> (WslBridgeStatus, Option<RunningBridge>) {
    // 1. 探测默认 WSL 发行版
    let distro_out = tokio::time::timeout(
        std::time::Duration::from_secs(4),
        wsl_tokio_command()
            .args(["--", "sh", "-lc", r#"printf "%s" "$WSL_DISTRO_NAME""#])
            .output(),
    )
    .await;

    let distro = match distro_out {
        Ok(Ok(out)) if out.status.success() => {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if name.is_empty() {
                return (WslBridgeStatus::NotApplicable, None);
            }
            name
        }
        _ => return (WslBridgeStatus::NotApplicable, None),
    };

    // 2. 在 WSL 内探测 http://127.0.0.1:<port>/health 并比对 instance_id
    let probe_script = format!(
        "curl -fsS --max-time 2 http://127.0.0.1:{port}/health 2>/dev/null || wget -qO- -T 2 http://127.0.0.1:{port}/health 2>/dev/null || true"
    );
    if let Ok(Ok(out)) = tokio::time::timeout(
        std::time::Duration::from_secs(4),
        wsl_tokio_command()
            .args(["-d", &distro, "--", "sh", "-lc", &probe_script])
            .output(),
    )
    .await
        && out.status.success()
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
        && val.get("instance_id").and_then(|v| v.as_str()) == Some(instance_id)
    {
        return (WslBridgeStatus::DirectMirrored, None);
    }

    // 3. 若已关闭自动桥接，直接提示用户
    if !auto_start_bridge {
        return (
            WslBridgeStatus::Unavailable {
                reason: "检测到 WSL NAT 模式且已关闭自动桥接；请在设置中开启或启用 networkingMode=mirrored".to_string(),
            },
            None,
        );
    }

    // 4. 检查 WSL 内 python3
    let py_ok = matches!(
        tokio::time::timeout(
            std::time::Duration::from_secs(4),
            wsl_tokio_command()
                .args(["-d", &distro, "--", "python3", "--version"])
                .output(),
        )
        .await,
        Ok(Ok(out)) if out.status.success()
    );
    if !py_ok {
        return (
            WslBridgeStatus::Unavailable {
                reason: "WSL 中未找到 python3，请安装 python3 或在 .wslconfig 中开启 networkingMode=mirrored".to_string(),
            },
            None,
        );
    }

    // 5. 拉起 stdio 多路复用回环转发桥
    let mut child = match wsl_tokio_command()
        .args([
            "-d",
            &distro,
            "--",
            "python3",
            "-u",
            "-c",
            WSL_BRIDGE_PY,
            &port.to_string(),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            return (
                WslBridgeStatus::Unavailable {
                    reason: format!("启动 WSL 回环转发桥失败：{err}"),
                },
                None,
            );
        }
    };

    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill().await;
        return (
            WslBridgeStatus::Unavailable {
                reason: "无法获取 WSL 桥接子进程 stdin 管道".to_string(),
            },
            None,
        );
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return (
            WslBridgeStatus::Unavailable {
                reason: "无法获取 WSL 桥接子进程 stdout 管道".to_string(),
            },
            None,
        );
    };

    // 等待 5s 内的首帧就绪握手（channel_id == 0, kind == Open）
    let ready =
        tokio::time::timeout(std::time::Duration::from_secs(5), read_frame(&mut stdout)).await;
    match ready {
        Ok(Ok(Some(frame))) if frame.channel_id == 0 && frame.kind == FrameKind::Open => {
            let (shutdown_tx, shutdown_rx) = oneshot::channel();
            let task = tokio::spawn(run_host_multiplexer(stdout, stdin, port, shutdown_rx));
            (
                WslBridgeStatus::Bridged { distro },
                Some(RunningBridge {
                    shutdown_tx: Some(shutdown_tx),
                    task,
                    child: Some(child),
                }),
            )
        }
        other => {
            let _ = child.kill().await;
            let mut stderr_text = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let mut buf = Vec::new();
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(1),
                    stderr.read_to_end(&mut buf),
                )
                .await;
                stderr_text = String::from_utf8_lossy(&buf).trim().to_string();
            }
            let detail = match other {
                Err(_) => "等待 WSL 桥接就绪超时".to_string(),
                Ok(Err(e)) => format!("读取就绪帧失败：{e}"),
                Ok(Ok(None)) => "WSL 桥接进程提前退出".to_string(),
                Ok(Ok(Some(f))) => format!("意外的就绪帧：ch={} kind={:?}", f.channel_id, f.kind),
            };
            let reason = if stderr_text.is_empty() {
                detail
            } else {
                format!("{detail}：{stderr_text}")
            };
            (WslBridgeStatus::Unavailable { reason }, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn frame_codec_roundtrip_and_eof() {
        let (mut writer, mut reader) = duplex(512 * 1024);
        let frames = vec![
            Frame {
                channel_id: 0,
                kind: FrameKind::Open,
                payload: Vec::new(),
            },
            Frame {
                channel_id: 7,
                kind: FrameKind::Data,
                payload: vec![0x42; 256 * 1024],
            },
            Frame {
                channel_id: 7,
                kind: FrameKind::Close,
                payload: Vec::new(),
            },
        ];

        let writer_frames = frames.clone();
        let wt = tokio::spawn(async move {
            for f in &writer_frames {
                write_frame(&mut writer, f).await.unwrap();
            }
        });

        for expected in frames {
            let got = read_frame(&mut reader).await.unwrap().unwrap();
            assert_eq!(got, expected);
        }
        wt.await.unwrap();
        assert!(read_frame(&mut reader).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn frame_codec_rejects_truncated_unknown_and_oversized() {
        // 截断头
        let mut partial_hdr: &[u8] = &[0, 0, 0, 1, 2];
        assert!(matches!(
            read_frame(&mut partial_hdr).await,
            Err(FrameError::Truncated)
        ));

        // 截断体
        let mut partial_body: &[u8] = &[0, 0, 0, 1, 2, 0, 0, 0, 4, b'a', b'b'];
        assert!(matches!(
            read_frame(&mut partial_body).await,
            Err(FrameError::Truncated)
        ));

        // 未知类型
        let mut unknown: &[u8] = &[0, 0, 0, 1, 9, 0, 0, 0, 0];
        assert!(matches!(
            read_frame(&mut unknown).await,
            Err(FrameError::UnknownKind(9))
        ));

        // 超限载荷
        let over = (MAX_FRAME_PAYLOAD as u32) + 1;
        let mut hdr = [0u8; FRAME_HEADER_LEN];
        hdr[4] = FrameKind::Data as u8;
        hdr[5..9].copy_from_slice(&over.to_be_bytes());
        let mut slice: &[u8] = &hdr;
        assert!(matches!(
            read_frame(&mut slice).await,
            Err(FrameError::PayloadTooLarge(_))
        ));
    }

    #[tokio::test]
    async fn host_multiplexer_handles_concurrent_connections_and_large_payload() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();

        // 简单回显服务
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16 * 1024];
                    loop {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if socket.write_all(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });

        // 模拟 WSL 侧与宿主侧两条单向管道
        let (wsl_to_host_w, wsl_to_host_r) = duplex(1024 * 1024);
        let (host_to_wsl_w, mut host_to_wsl_r) = duplex(1024 * 1024);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        let mux = tokio::spawn(run_host_multiplexer(
            wsl_to_host_r,
            host_to_wsl_w,
            port,
            shutdown_rx,
        ));

        let mut writer = wsl_to_host_w;
        // 3 路并发连接，其中第 2 路发送 > 64 KiB 大载荷
        let payloads: Vec<(u32, Vec<u8>)> = vec![
            (1, b"hello-channel-1".to_vec()),
            (2, vec![0x5a; 96 * 1024]),
            (3, b"hello-channel-3".to_vec()),
        ];

        for (ch, _) in &payloads {
            write_frame(
                &mut writer,
                &Frame {
                    channel_id: *ch,
                    kind: FrameKind::Open,
                    payload: Vec::new(),
                },
            )
            .await
            .unwrap();
        }
        for (ch, data) in &payloads {
            write_frame(
                &mut writer,
                &Frame {
                    channel_id: *ch,
                    kind: FrameKind::Data,
                    payload: data.clone(),
                },
            )
            .await
            .unwrap();
        }

        let mut received: HashMap<u32, Vec<u8>> = HashMap::new();
        while payloads
            .iter()
            .any(|(ch, data)| received.get(ch).map(Vec::len).unwrap_or(0) < data.len())
        {
            let frame = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                read_frame(&mut host_to_wsl_r),
            )
            .await
            .unwrap()
            .unwrap()
            .unwrap();
            assert_eq!(frame.kind, FrameKind::Data);
            received
                .entry(frame.channel_id)
                .or_default()
                .extend_from_slice(&frame.payload);
        }

        for (ch, data) in &payloads {
            assert_eq!(received.get(ch), Some(data));
            write_frame(
                &mut writer,
                &Frame {
                    channel_id: *ch,
                    kind: FrameKind::Close,
                    payload: Vec::new(),
                },
            )
            .await
            .unwrap();
        }

        let _ = shutdown_tx.send(());
        mux.await.unwrap();
        server.abort();
    }

    #[cfg(not(target_os = "windows"))]
    #[tokio::test]
    async fn non_windows_manager_returns_not_applicable() {
        let mgr = WslBridgeManager::new();
        let status = mgr.sync(52033, "inst-1", true).await;
        assert_eq!(status, WslBridgeStatus::NotApplicable);
        assert_eq!(mgr.status().await, WslBridgeStatus::NotApplicable);
    }

    #[test]
    fn embedded_python_script_is_loopback_only() {
        assert!(WSL_BRIDGE_PY.contains("host='127.0.0.1'"));
        assert!(!WSL_BRIDGE_PY.contains("0.0.0.0"));
    }
}
