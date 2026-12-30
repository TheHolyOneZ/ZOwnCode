import { Globe, ImageIcon, Plug, Search, SpellCheck, SquareTerminal, X } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { LIST, ROW } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { Switch } from "@/components/ui/switch";
import { ModelPicker } from "@/features/composer/ModelPicker";
import { cn } from "@/lib/cn";
import type { KeepDays } from "@/lib/desk";
import { errorMessage, ipc } from "@/lib/ipc";
import { findModel } from "@/lib/models";
import { fitting, MODE_NAME, MODES } from "@/lib/modes";
import { inTauri } from "@/lib/platform";
import type { ApprovalMode, ApprovalRule, ChatMode, ModelInfo, ModelRef } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useChecks } from "@/stores/checks";
import { useMemories } from "@/stores/memories";
import { useUi } from "@/stores/ui";
import { Group, Header, Row, Rows } from "./parts";
import { SafeBox } from "./SafeBox";

export function Agent() {
  const defaultApproval = useUi((s) => s.defaultApproval);
  const defaultMode = useUi((s) => s.defaultMode);
  const ownCopies = useUi((s) => s.ownCopies);
  const keepProjects = useUi((s) => s.keepProjects);
  const setKeepProjects = useUi((s) => s.setKeepProjects);
  const setDefaultApproval = (approvalMode: ApprovalMode) => {
    useUi.getState().setDefaultApproval(approvalMode);
    useChats.getState().setDraft({ approvalMode });
  };
  const setDefaultMode = (mode: ChatMode) => {
    useUi.getState().setDefaultMode(mode);
    const { models, draft, setDraft } = useChats.getState();
    setDraft({ mode: fitting(mode, findModel(models, draft.model)?.providerKind) });
  };
  const setOwnCopies = (on: boolean) => {
    useUi.getState().setOwnCopies(on);
    useChats.getState().setDraft({ ownCopy: on });
  };
  const suggest = useMemories((s) => s.suggest);
  const setSuggest = useMemories((s) => s.setSuggest);
  const checks = useChecks((s) => s.settings);
  const [rules, setRules] = useState<ApprovalRule[] | null>(null);

  useEffect(() => {
    void useChecks.getState().load();
    if (!inTauri) {
      setRules([]);
      return;
    }
    ipc
      .listApprovalRules()
      .then(setRules)
      .catch((e) => toast.error(errorMessage(e)));
  }, []);

  const remove = async (rule: ApprovalRule) => {
    setRules((r) => r?.filter((x) => x.id !== rule.id) ?? null);
    try {
      await ipc.deleteApprovalRule(rule.id);
      if (rule.tool === "check_code") void useChecks.getState().load();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const commands = rules?.filter((r) => r.tool === "run_command") ?? [];
  const domains = rules?.filter((r) => r.tool === "web_fetch") ?? [];
  const searches = rules?.filter((r) => r.tool === "web_search") ?? [];
  const checked = rules?.filter((r) => r.tool === "check_code") ?? [];
  const mcpTools = rules?.filter((r) => r.tool === "mcp") ?? [];
  const pictures = rules?.filter((r) => r.tool === "create_image") ?? [];

  return (
    <>
      <Header
        title="Behavior"
        sub="How much an agent may do on its own, and what it has standing permission for."
      />
      <Rows>
        <Row
          label="New chats start in"
          hint={
            defaultMode === "native"
              ? "Runs Claude Code or Codex as installed. With any other model, a new chat starts in Agent."
              : "The mode every new chat begins with. You can still change it per chat from the message box."
          }
        >
          <Segmented<ChatMode>
            value={defaultMode}
            onChange={setDefaultMode}
            options={MODES.map((value) => ({ value, label: MODE_NAME[value] }))}
          />
        </Row>
        <Row
          label="Approval in new chats"
          hint="How much they may do without asking. This too can be changed per chat."
        >
          <Segmented<ApprovalMode>
            value={defaultApproval}
            onChange={setDefaultApproval}
            options={[
              { value: "ask", label: "Ask first" },
              { value: "auto_edit", label: "Auto-edit" },
              { value: "full_auto", label: "Full auto" },
            ]}
          />
        </Row>
        <SafeBox />
        <Row
          label="Projects stay in the sidebar for"
          hint="Counted from when you last used them. Pinned projects and projects with work going on always stay. All of them are under All projects."
        >
          <Segmented<string>
            value={String(keepProjects)}
            onChange={(days) => setKeepProjects(Number(days) as KeepDays)}
            options={[
              { value: "1", label: "1 day" },
              { value: "3", label: "3 days" },
              { value: "7", label: "1 week" },
              { value: "30", label: "1 month" },
              { value: "0", label: "Always" },
            ]}
          />
        </Row>
        <Row
          label="Give new chats their own copy"
          hint="Each new chat works in a separate copy of the project, a Git worktree, and you bring its changes over when you like them. Only for projects in Git."
        >
          <Switch checked={ownCopies} onCheckedChange={setOwnCopies} />
        </Row>
        <Row
          label="Suggest memories after chats"
          hint="A quick pass after each chat proposes facts worth keeping. Costs one small extra request per chat."
        >
          <Switch checked={suggest} onCheckedChange={(v) => void setSuggest(v)} />
        </Row>

        <HelperModel />
        <Row
          label="Check edits for errors"
          hint="After an edit, the agent gets the errors your language tools find in that file, like TypeScript, rust-analyzer or Pyright. Uses what is already installed and asks once per project."
        >
          <Switch
            checked={checks?.enabled ?? true}
            disabled={!checks}
            onCheckedChange={(v) => void useChecks.getState().setEnabled(v)}
          />
        </Row>
      </Rows>
      <Group
        title="Always allowed"
        hint="Commands and websites you approved with “Always allow”. Dangerous commands still ask every time, and chained commands never match a rule."
      >
        {rules !== null && rules.length === 0 && <p className="text-ui text-fg-3">Nothing yet.</p>}
        <RuleList title="Commands" icon={SquareTerminal} rules={commands} onRemove={remove} />
        <RuleList title="Websites" icon={Globe} rules={domains} onRemove={remove} />
        <RuleList title="Web search" icon={Search} rules={searches} onRemove={remove} />
        <RuleList
          title="Image and video models"
          icon={ImageIcon}
          rules={pictures}
          onRemove={remove}
        />
        <RuleList title="Error checks" icon={SpellCheck} rules={checked} onRemove={remove} />
        <RuleList title="Connected tools" icon={Plug} rules={mcpTools} onRemove={remove} />
      </Group>
    </>
  );
}

const canHelp = (m: ModelInfo) =>
  m.providerKind !== "acp" && m.caps.tools && m.contextWindow >= 32_000;

function HelperModel() {
  const [model, setModel] = useState<ModelRef | null>(null);
  const usual = useChats((s) => s.defaultModel);

  useEffect(() => {
    if (!inTauri) return;
    ipc
      .helperModel()
      .then(setModel)
      .catch((e) => toast.error(errorMessage(e)));
  }, []);

  const choose = async (next: ModelRef | null) => {
    const before = model;
    setModel(next);
    try {
      await ipc.setHelperModel(next);
    } catch (e) {
      setModel(before);
      toast.error(errorMessage(e));
    }
  };

  return (
    <Row
      label="Helpers use"
      hint="For broad questions the agent can send up to four helpers that read the project at the same time and report back. A cheaper model saves money here."
    >
      <div className="flex shrink-0 items-center gap-2">
        {model && <ModelPicker value={model} only={canHelp} onChange={(m) => void choose(m)} />}
        <Segmented<"same" | "own">
          value={model ? "own" : "same"}
          onChange={(v) => void choose(v === "same" ? null : (model ?? usual ?? null))}
          options={[
            { value: "same", label: "Same as the chat" },
            { value: "own", label: "Another model" },
          ]}
        />
      </div>
    </Row>
  );
}

function RuleList({
  title,
  icon: Icon,
  rules,
  onRemove,
}: {
  title: string;
  icon: typeof Globe;
  rules: ApprovalRule[];
  onRemove: (r: ApprovalRule) => void;
}) {
  if (rules.length === 0) return null;
  return (
    <div>
      <p className="mb-1.5 text-2xs text-fg-3">{title}</p>
      <div className={LIST}>
        {rules.map((r) => (
          <div key={r.id} className={cn(ROW, "group flex h-9 items-center gap-2.5 pr-2 pl-4")}>
            <Icon className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
            <code className="min-w-0 flex-1 truncate font-mono text-[12.5px] text-fg">
              {r.pattern}
            </code>
            <span className="shrink-0 text-2xs text-fg-4">
              {r.projectName ? `in ${r.projectName}` : "everywhere"}
            </span>
            <button
              type="button"
              aria-label={`Stop allowing ${r.pattern}`}
              onClick={() => onRemove(r)}
              className="grid size-6 place-items-center rounded-[5px] text-fg-4 opacity-0 transition-opacity group-hover:opacity-100 hover:bg-glass-2 hover:text-rose focus-visible:opacity-100"
            >
              <X className="size-3.5" />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
