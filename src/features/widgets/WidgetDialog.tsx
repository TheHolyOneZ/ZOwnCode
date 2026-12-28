import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { FIELD } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { cn } from "@/lib/cn";
import { type Desktop, localAddress, TEMPLATES } from "@/lib/ownWidgets";
import { isMac } from "@/lib/platform";
import { type OwnKind, type OwnWidget, useUi } from "@/stores/ui";
import { useEditing } from "./editing";
import { useFolder, useOutput } from "./OwnWidget";

const EVERY = [
  { value: "0", label: "Once" },
  { value: "5", label: "5 s" },
  { value: "30", label: "30 s" },
  { value: "60", label: "1 min" },
  { value: "600", label: "10 min" },
];

const desktop: Desktop = isMac ? "mac" : /Windows/i.test(navigator.userAgent) ? "windows" : "linux";
const close = () => useEditing.setState({ open: false, id: undefined, done: undefined });

export function WidgetDialog() {
  const { open, id } = useEditing();
  const known = useUi((s) => (id ? s.ownWidgets[id] : undefined));
  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent className="w-[520px] p-5">
        <DialogTitle className="text-chat font-medium text-fg">
          {known ? "Edit this widget" : "Make a widget"}
        </DialogTitle>
        <DialogDescription className="sr-only">
          Choose what it shows and give it a name.
        </DialogDescription>
        {open && <Form key={id ?? "new"} known={known} />}
      </DialogContent>
    </Dialog>
  );
}

function Form({ known }: { known?: OwnWidget }) {
  const [kind, setKind] = useState<OwnKind>(known?.kind ?? "command");
  const [name, setName] = useState(known?.name ?? "");
  const [text, setText] = useState(known?.text ?? "");
  const [command, setCommand] = useState(known?.command ?? "");
  const [every, setEvery] = useState(String(known?.every ?? 30));
  const [url, setUrl] = useState(known?.url ?? "");
  const folder = useFolder();
  const address = localAddress(url);
  const ready = kind === "note" || (kind === "command" ? !!command.trim() : !!address);
  const usual = {
    note: "Note",
    command: command.trim().split(/\s+/)[0],
    page: address ? new URL(address).host : "",
  }[kind];
  const save = () => {
    const id = useUi.getState().saveWidget({
      id: known?.id,
      kind,
      name: name.trim() || usual.slice(0, 40) || "Widget",
      ...(kind === "note" ? { text } : {}),
      ...(kind === "command" ? { command: command.trim(), every: Number(every) } : {}),
      ...(kind === "page" ? { url: address ?? "" } : {}),
    });
    const { done } = useEditing.getState();
    close();
    if (!known) done?.(id);
  };
  const label = "mb-1.5 block text-2xs text-fg-3";
  return (
    <form
      className="mt-4 flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) save();
      }}
    >
      {!known && (
        <Segmented<OwnKind>
          value={kind}
          onChange={setKind}
          className="self-start"
          options={[
            { value: "command", label: "Command" },
            { value: "note", label: "Note" },
            { value: "page", label: "Local page" },
          ]}
        />
      )}
      {kind === "command" && (
        <>
          <div>
            <label className={label} htmlFor="widget-command">
              Shows what this command prints{folder ? ", run in the chat's project" : ""}
            </label>
            <input
              id="widget-command"
              autoFocus
              value={command}
              onChange={(e) => setCommand(e.target.value)}
              spellCheck={false}
              placeholder="git status -sb"
              className={cn(FIELD, "h-8 w-full font-mono text-[12px]")}
            />
            {!known && (
              <div className="mt-2 flex flex-wrap gap-1">
                {TEMPLATES[desktop].map((t) => (
                  <Button
                    key={t.name}
                    size="xs"
                    variant="secondary"
                    onClick={() => {
                      setCommand(t.command);
                      setName(t.name);
                      setEvery(String(t.every));
                    }}
                  >
                    {t.name}
                  </Button>
                ))}
              </div>
            )}
          </div>
          <Try command={command} />
          <div>
            <span className={label}>Run it again every</span>
            <Segmented value={every} onChange={setEvery} options={EVERY} />
          </div>
        </>
      )}
      {kind === "note" && (
        <div>
          <label className={label} htmlFor="widget-text">
            Text. You can change it in the widget at any time
          </label>
          <textarea
            id="widget-text"
            autoFocus
            rows={5}
            value={text}
            onChange={(e) => setText(e.target.value)}
            className={cn(FIELD, "w-full resize-none py-2")}
          />
        </div>
      )}
      {kind === "page" && (
        <div>
          <label className={label} htmlFor="widget-url">
            Address of a page on this computer
          </label>
          <input
            id="widget-url"
            autoFocus
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            spellCheck={false}
            placeholder="localhost:3000"
            className={cn(FIELD, "h-8 w-full font-mono text-[12px]")}
          />
          {url.trim() && !address && (
            <p className="mt-1.5 text-2xs text-amber">
              Only http pages on localhost or 127.0.0.1 work here.
            </p>
          )}
        </div>
      )}
      <div>
        <label className={label} htmlFor="widget-name">
          Name
        </label>
        <input
          id="widget-name"
          value={name}
          maxLength={40}
          onChange={(e) => setName(e.target.value)}
          placeholder={usual || "Widget"}
          className={cn(FIELD, "h-8 w-full")}
        />
      </div>
      <div className="mt-1 flex justify-end gap-1.5">
        <Button size="sm" onClick={close}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" type="submit" disabled={!ready}>
          {known ? "Save" : "Add it"}
        </Button>
      </div>
    </form>
  );
}

function Try({ command }: { command: string }) {
  const [tried, setTried] = useState("");
  const { text, bad } = useOutput(tried, 0, !!tried);
  return (
    <div>
      <div className="flex items-center gap-2">
        <Button
          size="xs"
          variant="secondary"
          disabled={!command.trim()}
          onClick={() => setTried(tried === command ? `${command} ` : command)}
        >
          Try it
        </Button>
        <span className="text-2xs text-fg-4">It runs on your computer, like in a terminal.</span>
      </div>
      {tried && (
        <pre
          className={cn(
            "well selectable mt-2 max-h-40 overflow-auto rounded-ctl p-2.5 font-mono text-[11.5px] leading-[1.55] text-fg-2",
            bad && "text-rose",
          )}
        >
          {text || " "}
        </pre>
      )}
    </div>
  );
}
