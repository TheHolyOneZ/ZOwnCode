import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Shortcut } from "@/components/ui/kbd";
import { FIELD } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { Switch } from "@/components/ui/switch";
import { accelerator, acceleratorKeys } from "@/lib/accelerator";
import { cn } from "@/lib/cn";
import { isMac } from "@/lib/platform";
import type { DesktopState, OnClose } from "@/lib/types";
import { useDesktop } from "@/stores/desktop";
import { Group, Header, Row, Rows } from "./parts";

export function Desktop() {
  const state = useDesktop((s) => s.state);
  useEffect(() => void useDesktop.getState().load(), []);
  return (
    <>
      <Header title="Desktop" sub="How ZOwnCode fits in with the rest of your system." />
      {state && <Options state={state} />}
    </>
  );
}

function Options({ state }: { state: DesktopState }) {
  const { settings, command, folderMenu, shells } = state;
  const { save, setCommand, setFolderMenu } = useDesktop.getState();
  const noTray = settings.tray && !state.trayShown && !isMac;
  return (
    <>
      <Rows>
        <Row
          label="When I close the window"
          hint={
            noTray
              ? "This desktop shows no tray icons, so the window is minimized instead of hidden."
              : "Chats that are still working go on in the background."
          }
        >
          <Segmented<OnClose>
            value={settings.onClose}
            onChange={(onClose) => void save({ onClose })}
            options={[
              { value: "quit", label: "Quit" },
              { value: "while_working", label: "Quit when idle" },
              { value: "always", label: "Keep running" },
            ]}
          />
        </Row>
        <Row
          label={isMac ? "Menu bar icon" : "Tray icon"}
          hint={
            noTray
              ? "This desktop has no place for tray icons right now."
              : "Lists the chats that work or need you, also while the window is hidden."
          }
        >
          <Switch checked={settings.tray} onCheckedChange={(tray) => void save({ tray })} />
        </Row>
        <GlobalShortcut state={state} />
        <Row
          label="Keep the computer awake"
          hint="While an agent works, or a chat waits for a plan limit to reset. The screen can still turn off."
        >
          <Switch
            checked={settings.keepAwake}
            onCheckedChange={(keepAwake) => void save({ keepAwake })}
          />
        </Row>
      </Rows>
      <Group list title="Notifications" hint="Only while ZOwnCode is in the background">
        <Row
          label="A chat needs you"
          hint="Short commands can be allowed or denied right in the notification. Everything longer opens the chat."
        >
          <Switch
            checked={settings.notifyWaiting}
            onCheckedChange={(notifyWaiting) => void save({ notifyWaiting })}
          />
        </Row>
        <Row label="A chat is done" hint="Shows how the answer begins, or what went wrong.">
          <Switch
            checked={settings.notifyDone}
            onCheckedChange={(notifyDone) => void save({ notifyDone })}
          />
        </Row>
      </Group>

      <Group list title="Terminal and files">
        <Row label="The zowncode command" hint={commandHint(state)}>
          {command.builtIn ? (
            <span className="text-ui text-fg-3">Installed</span>
          ) : (
            <Switch checked={command.installed} onCheckedChange={(on) => void setCommand(on)} />
          )}
        </Row>
        {!isMac && (
          <Row label="Open in ZOwnCode" hint={folderHint(folderMenu.places)}>
            <Switch
              checked={folderMenu.installed}
              disabled={folderMenu.places.length === 0}
              onCheckedChange={(on) => void setFolderMenu(on)}
            />
          </Row>
        )}
        {shells.length > 1 && (
          <Row label="Shell for new terminals" hint="Agents always use the system's own shell.">
            <select
              aria-label="Shell for new terminals"
              value={settings.terminalShell ?? ""}
              onChange={(e) => void save({ terminalShell: e.target.value || undefined })}
              className={cn(FIELD, "h-8 max-w-[190px]")}
            >
              <option value="">Default</option>
              {shells.map((s) => (
                <option key={s.path} value={s.path}>
                  {s.name}
                </option>
              ))}
            </select>
          </Row>
        )}
      </Group>
    </>
  );
}

function commandHint({ command }: DesktopState): string {
  if (command.installed && !command.reachable)
    return `It is in ${command.path}, but your shell doesn't look in that folder yet. Add the folder to your PATH.`;
  return "Type zowncode . in a terminal to open that folder here.";
}

function folderHint(places: string[]): string {
  if (places.length === 0) return "None of the file managers this works with is installed.";
  return `Adds an entry to the right-click menu of folders in ${places.join(", ")}.`;
}

function GlobalShortcut({ state }: { state: DesktopState }) {
  const { settings, shortcut, suggestedShortcut } = state;
  const { save } = useDesktop.getState();
  const [recording, setRecording] = useState(false);
  const on = !!settings.shortcut;

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(false);
      const keys = accelerator(e);
      if (!keys) return;
      setRecording(false);
      void save({ shortcut: keys });
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => window.removeEventListener("keydown", onKey, { capture: true });
  }, [recording, save]);

  let hint = "Brings ZOwnCode to the front from anywhere, and hides it again.";
  if (shortcut.problem) hint = shortcut.problem;
  else if (on && shortcut.bySystem && shortcut.on)
    hint = shortcut.shown
      ? `Your system assigned ${shortcut.shown}. You can change it in the system settings.`
      : "Your system has the shortcut, but no keys yet. Choose them in the system settings.";
  else if (on && shortcut.bySystem) hint = "Waiting for your system to confirm the keys.";

  return (
    <Row label="Global shortcut" hint={hint}>
      <div className="flex shrink-0 items-center gap-2.5">
        {on && !shortcut.bySystem && (
          <Button variant="secondary" size="sm" onClick={() => setRecording((r) => !r)}>
            {recording ? (
              "Press the keys"
            ) : (
              <Shortcut keys={acceleratorKeys(settings.shortcut ?? "", isMac)} />
            )}
          </Button>
        )}
        <Switch
          checked={on}
          onCheckedChange={(want) => void save({ shortcut: want ? suggestedShortcut : undefined })}
        />
      </div>
    </Row>
  );
}
