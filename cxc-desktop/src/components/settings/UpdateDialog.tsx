import { ExternalLink, Download } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Messages } from "@/lib/i18n";
import type { UpdateInfo } from "@/lib/types";

interface UpdateDialogProps {
  open: boolean;
  info: UpdateInfo | null;
  t: Messages;
  onClose: () => void;
  onOpenUrl: (url: string) => void;
}

function formatPublished(value: string): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString();
}

function ReleaseNotes({ notes }: { notes: string }) {
  const lines = notes.split("\n");
  return (
    <div className="max-h-64 space-y-1 overflow-y-auto rounded-lg border border-border bg-background p-3 text-xs leading-relaxed text-foreground">
      {lines.map((line, index) => {
        const key = `${index}-${line}`;
        if (line.startsWith("### ")) {
          return (
            <p key={key} className="pt-1.5 text-xs font-semibold text-muted-foreground">
              {line.slice(4)}
            </p>
          );
        }
        if (line.startsWith("## ") || line.startsWith("# ")) {
          return (
            <p key={key} className="pt-1 text-[13px] font-semibold text-foreground">
              {line.replace(/^#+\s+/, "")}
            </p>
          );
        }
        if (line.startsWith("- ")) {
          return (
            <p key={key} className="flex gap-1.5 pl-1">
              <span className="text-subtle-foreground">•</span>
              <span>{line.slice(2)}</span>
            </p>
          );
        }
        if (!line.trim()) return <div key={key} className="h-1" />;
        return <p key={key}>{line}</p>;
      })}
    </div>
  );
}

export function UpdateDialog({
  open,
  info,
  t,
  onClose,
  onOpenUrl,
}: UpdateDialogProps) {
  const target = info?.download_url || info?.release_url;
  const published = formatPublished(info?.published_at ?? "");

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-h-[88vh] sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t.newVersion(info?.latest_version ?? "")}</DialogTitle>
          <DialogDescription>
            {t.version} {info?.current_version}
            {published ? ` · ${t.publishedAt} ${published}` : ""}
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-5 py-4">
          <p className="text-xs font-medium text-muted-foreground">{t.releaseNotes}</p>
          {info?.release_notes ? (
            <ReleaseNotes notes={info.release_notes} />
          ) : (
            <p className="rounded-lg border border-border bg-background px-3 py-2 text-xs text-muted-foreground">
              {t.noReleaseNotes}
            </p>
          )}
        </div>

        <DialogFooter>
          {info?.release_url ? (
            <Button
              variant="ghost"
              size="sm"
              className="mr-auto"
              onClick={() => onOpenUrl(info.release_url)}
            >
              <ExternalLink className="size-3.5" />
              {t.viewOnGithub}
            </Button>
          ) : null}
          <Button variant="ghost" size="sm" onClick={onClose}>
            {t.later}
          </Button>
          <Button
            size="sm"
            disabled={!target}
            onClick={() => target && onOpenUrl(target)}
          >
            <Download className="size-3.5" />
            {info?.download_url ? t.downloadInstaller : t.openReleasePage}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
