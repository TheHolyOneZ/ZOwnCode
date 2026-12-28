import {
  ArrowUp,
  FileText,
  ListPlus,
  Paperclip,
  ShieldCheck,
  Sparkles,
  Square,
  SquareSlash,
  Zap,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import {
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { Meter, meterTone } from "@/components/ui/meter";
import { Tip } from "@/components/ui/tooltip";
import type { CreateRequest } from "@/features/media/MediaCard";
import { nextAgentMode } from "@/lib/agentOptions";
import { alternatives } from "@/lib/alternatives";
import { cn } from "@/lib/cn";
import { basename, dirname } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { baseIn, madeIn, orderIn } from "@/lib/media";
import { findModel } from "@/lib/models";
import { inTauri } from "@/lib/platform";
import { replyTo, waitingFor } from "@/lib/questions";
import {
  type AgentInfo,
  type ApprovalMode,
  type Chat,
  EFFORTS,
  type LimitRules,
  type MediaKind,
  type MediaRequest,
  type ModelRef,
  type OwnCommand,
  type Skill,
} from "@/lib/types";
import { leftLine, percentLeft, resetLabel, windowName } from "@/lib/usage";
import { useAgent, useAgents } from "@/stores/agents";
import { useChats, useModel } from "@/stores/chats";
import { NEW_CHAT, NEW_MEDIA, useDrafts } from "@/stores/drafts";
import { useLimits } from "@/stores/limits";
import { useMedia, useMediaModel } from "@/stores/media";
import { useOwnCommands } from "@/stores/ownCommands";
import { checkedLabel, tightest, usageBlocked, usePlan, usePlanAccount } from "@/stores/plan";
import { useSkills } from "@/stores/skills";
import { useSpeech } from "@/stores/speech";
import { useUi } from "@/stores/ui";
import { useRun, useWorkflows } from "@/stores/workflows";
import { RunClock } from "../chat/RunClock";
import { AgentOptions, useAgentChoices } from "./AgentOptions";
import { type Attached, AttachmentStrip, DropHint, useAttachments } from "./attachments";
import { ChatSkills } from "./ChatSkills";
import { ContextControl } from "./ContextControl";
import { ContinueStrip, HelperMenu } from "./Continue";
import { CreateBar, CreateMenu } from "./Create";
import { type AppCommand, commandsFor, notNow, typedCommand } from "./commands";
import { EffortControl } from "./EffortControl";
import { LaterBar } from "./LaterBar";
import {
  insertMention,
  insertSlash,
  type MentionQuery,
  mentionAt,
  type SuggestItem,
  SuggestMenu,
  slashAt,
  useFileSearch,
} from "./Mentions";
import { MODE_PLACEHOLDER, ModeControl, nextMode, runsNative } from "./ModeControl";
import { ModelPicker } from "./ModelPicker";
import { Queue } from "./Queue";
import { VoiceBar, VoiceButton, VoiceSetup } from "./Voice";
import { WatchBar } from "./WatchBar";
import { WorkflowPicker } from "./WorkflowPicker";

const GROWS_BY_ITSELF = typeof CSS !== "undefined" && !!CSS.supports?.("field-sizing", "content");

interface ComposerProps {
  chat?: Chat;
  variant?: "dock" | "hero";
  top?: React.ReactNode;
}

function slashItems(
  query: string,
  agent: AgentInfo | undefined,
  skills: Skill[],
  commands: AppCommand[],
  found: OwnCommand[],
): SuggestItem[] {
  const q = query.toLowerCase();
  const own = (agent?.commands ?? []).filter((c) => c.name.toLowerCase().includes(q));
  const usable = skills.filter((s) => s.enabled);
  const taken = new Set([...own, ...usable, ...found].map((x) => x.name));
  const known = new Set([...own, ...usable].map((x) => x.name));
  return [
    ...commands
      .filter((c) => c.name.startsWith(q) && !taken.has(c.name))
      .map((c) => ({ value: c.name, label: `/${c.name}`, detail: c.detail, icon: c.icon })),
    ...own.map((c) => ({ value: c.name, label: `/${c.name}`, detail: c.description })),
    ...usable
      .filter((s) => s.name.includes(q) && !own.some((c) => c.name === s.name))
      .map((s) => ({ value: s.name, label: `/${s.name}`, detail: s.description })),
    ...found
      .filter((c) => c.name.toLowerCase().includes(q) && !known.has(c.name))
      .sort((a, b) => Number(b.project) - Number(a.project) || Number(a.skill) - Number(b.skill))
      .map((c) => ({
        value: c.name,
        label: `/${c.name}`,
        detail: [c.hint, c.description].filter(Boolean).join("  "),
        icon: c.skill ? undefined : SquareSlash,
      })),
  ].slice(0, 80);
}

export function Composer({ chat, variant = "dock", top }: ComposerProps) {
  const draft = useChats((s) => s.draft);
  const context = useChats((s) =>
    chat
      ? (s.context[chat.id] ??
        s.messages[chat.id]?.findLast((m) => m.usage?.contextTokens)?.usage?.contextTokens)
      : undefined,
  );
  const { setDraft, patchChat, send: sendMessage, stop } = useChats.getState();
  const openSettings = useUi((s) => s.openSettings);
  const studio = chat ? chat.media : variant === "hero" && draft.media;
  const key = chat?.id ?? (studio ? NEW_MEDIA : NEW_CHAT);
  const text = useDrafts((s) => s.text[key] ?? "");
  const setText = useCallback((value: string) => useDrafts.getState().setText(key, value), [key]);
  const [sending, setSending] = useState(false);
  const ta = useRef<HTMLTextAreaElement>(null);
  const beginRef = useRef<(kind: MediaKind, from?: Attached) => unknown>(() => {});

  const modelRef = chat?.model ?? draft.model;
  const model = useModel(modelRef);
  const effort = chat?.effort ?? draft.effort;
  const approval = chat?.approvalMode ?? draft.approvalMode;
  const mode = chat?.mode ?? draft.mode;
  const setMode = (m: typeof mode) =>
    chat ? patchChat(chat.id, { mode: m }) : setDraft({ mode: m });
  const running = chat?.status === "running" || chat?.status === "waiting";
  const order = useMedia((s) => s.orders[key]);
  const maker = useMediaModel(order);
  const picked = useMedia((s) => s.bases[key]);
  const talk = useChats((s) => (studio && chat ? s.messages[chat.id] : undefined));
  const made = useMemo(() => madeIn(talk), [talk]);
  const from = baseIn(made, picked);
  const lastOrder = useMemo(() => orderIn(talk?.findLast((m) => orderIn(m))), [talk]);
  const loaded = useMedia((s) => s.overview !== null);
  const noMakers = useMedia((s) => s.overview !== null && s.overview.models.length === 0);
  const waitsForOrder = studio && !order && loaded && !noMakers && (!chat || !!talk);
  useEffect(() => {
    if (waitsForOrder) void useMedia.getState().settle(key, lastOrder);
  }, [waitsForOrder, key, lastOrder]);
  const workflow = useWorkflows((s) => s.picked);
  const run = useRun(chat?.id);
  const asked = useChats((s) =>
    chat?.status === "waiting" ? waitingFor(s.messages[chat.id]) : undefined,
  );
  const planWaits = run?.status === "waiting" && run.steps[run.position]?.step.kind === "plan";
  const projectIds = chat?.projectIds ?? draft.projectIds;
  const external = model?.providerKind === "acp";
  const agent = useAgent(external ? model.providerId : undefined);
  const agentChoices = useAgentChoices(agent, chat?.id);
  const nativeLost = mode === "native" && !!model && !external && !runsNative(model.providerKind);
  useEffect(() => {
    if (nativeLost) setMode("agent");
  });

  const making = studio || !!order;
  const typing = studio && !!from && !running && text.trim().length > 1;
  useEffect(() => {
    if (typing) void ipc.mediaWarmHelper().catch(() => {});
  }, [typing]);

  const [mentioned, setMention] = useState<MentionQuery | null>(null);
  const [slashed, setSlash] = useState<MentionQuery | null>(null);
  const mention = mentioned && text[mentioned.start] === "@" ? mentioned : null;
  const slash = slashed && text.startsWith("/") ? slashed : null;
  const [mentionIdx, setMentionIdx] = useState(0);
  const fileResults = useFileSearch(projectIds, mention, chat?.id);
  const allSkills = useSkills((s) => s.skills);
  const found = useOwnCommands(modelRef?.providerId, projectIds, slash !== null);
  const commandContext = { chat, projectIds, mode };
  const commands = commandsFor(commandContext).filter(
    (c) =>
      !agent?.commands.some((x) => x.name === c.name) &&
      !allSkills.some((s) => s.enabled && s.name === c.name) &&
      !found.some((f) => f.name === c.name),
  );
  const suggestions: SuggestItem[] = slash
    ? slashItems(slash.query, agent, allSkills, commands, found)
    : fileResults.map((p) => ({ value: p, label: basename(p), detail: dirname(p) }));
  const mentionOpen = mention !== null || slash !== null;
  const syncMention = (value: string, caret: number) => {
    if (studio) return;
    const sq = slashAt(value, caret);
    const q = sq ? null : mentionAt(value, caret);
    setSlash(sq);
    setMention(q);
    if (q?.query !== mention?.query || sq?.query !== slash?.query) setMentionIdx(0);
  };
  const closeSuggest = () => {
    setMention(null);
    setSlash(null);
  };
  const pickMention = (value: string) => {
    const command = slash && commands.find((c) => c.name === value);
    if (command?.create) {
      setText("");
      closeSuggest();
      begin(command.create);
      return;
    }
    if (command?.run && !command.takes) {
      setText("");
      closeSuggest();
      command.run(commandContext, "");
      return;
    }
    let next: { text: string; caret: number } | null = null;
    if (slash) next = insertSlash(text, value);
    else if (mention) next = insertMention(text, mention, value);
    if (!next) return;
    const { text: t, caret } = next;
    setText(t);
    closeSuggest();
    requestAnimationFrame(() => {
      ta.current?.focus();
      ta.current?.setSelectionRange(caret, caret);
    });
  };

  useEffect(() => {
    const onMention = (e: Event) => {
      const path = (e as CustomEvent<string>).detail;
      const el = ta.current;
      const value = el?.value ?? "";
      const caret = el?.selectionStart ?? value.length;
      const pad = caret > 0 && !/\s$/.test(value.slice(0, caret)) ? " " : "";
      const token = `${pad}@${path} `;
      const next = value.slice(0, caret) + token + value.slice(caret);
      setText(next);
      requestAnimationFrame(() => {
        el?.focus();
        el?.setSelectionRange(caret + token.length, caret + token.length);
      });
    };
    const onInsert = (e: Event) => {
      const block = (e as CustomEvent<string>).detail;
      const el = ta.current;
      const before = (el?.value ?? "").trimEnd();
      const next = `${before ? `${before}\n\n` : ""}${block}\n`;
      setText(next);
      requestAnimationFrame(() => {
        el?.focus();
        el?.setSelectionRange(next.length, next.length);
      });
    };
    const onCreate = (e: Event) => {
      const { kind, from } = (e as CustomEvent<CreateRequest>).detail;
      void beginRef.current(kind, from);
    };
    window.addEventListener("zown:create", onCreate);
    window.addEventListener("zown:mention", onMention);
    window.addEventListener("zown:insert", onInsert);
    return () => {
      window.removeEventListener("zown:create", onCreate);
      window.removeEventListener("zown:mention", onMention);
      window.removeEventListener("zown:insert", onInsert);
    };
  }, [setText]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure whenever the text changes
  useEffect(() => {
    const el = ta.current;
    if (!el || GROWS_BY_ITSELF) return;
    el.style.height = "0px";
    el.style.height = `${Math.min(el.scrollHeight, window.innerHeight * 0.4)}px`;
  }, [text]);

  useEffect(() => {
    if (variant === "hero" || chat?.id) ta.current?.focus();
  }, [variant, chat?.id]);

  const make = async (value: string, request: MediaRequest) => {
    if (!value || sending) return;
    const attached = attach.items;
    const images = attached.flatMap((a) =>
      a.kind === "image" ? [{ mediaType: a.mediaType, data: a.data, name: a.name }] : [],
    );
    const model = useMedia
      .getState()
      .overview?.models.find(
        (m) => m.providerId === request.providerId && m.modelId === request.modelId,
      );
    if (images.length > 1) {
      toast.error("Only one image can be used at a time. Remove the others.");
      return;
    }
    if (images.length === 1 && model && !model.edits) {
      toast.error(`${model.name} can't work from an image. Choose another model above.`);
      return;
    }
    const { sent, end, continueFrom } = useMedia.getState();
    sent(request, images.length > 0);
    setText("");
    attach.clear();
    if (studio) continueFrom(key, undefined);
    else end(key);
    const base = studio ? picked : undefined;
    if (running && chat) {
      useChats.getState().queue(chat.id, { text: value, images, files: [], create: request, base });
      return;
    }
    setSending(true);
    window.dispatchEvent(new Event("zown:latest"));
    const ok = await sendMessage(value, { images, files: [], create: request, base });
    if (!ok) {
      setText(value);
      attach.restore(attached);
      if (studio) continueFrom(key, picked);
      useMedia.setState((s) => ({ orders: { ...s.orders, [key]: request } }));
    }
    setSending(false);
  };

  const sendRef = useRef<() => Promise<void>>(async () => {});
  const send = async () => {
    const speech = useSpeech.getState();
    if (speech.phase !== "off" && speech.key === key) {
      speech.finish(() => setTimeout(() => void sendRef.current(), 30));
      return;
    }
    const said = studio ? null : typedCommand(text, commands);
    const typed = attach.items.length && !said?.command.create ? null : said;
    if (typed?.command.create && !order) {
      const pictures = attach.items.filter((a) => a.kind === "image");
      if (!typed.rest) {
        setText("");
        begin(typed.command.create);
        return;
      }
      const asked = await useMedia.getState().request(typed.command.create, pictures.length > 0);
      if (!asked) {
        void useMedia.getState().begin(key, typed.command.create, pictures.length > 0);
        return;
      }
      await make(typed.rest, asked);
      return;
    }
    if (order) {
      await make(text.trim(), order);
      return;
    }
    if (studio) {
      if (noMakers) toGetModels();
      return;
    }
    if (typed?.command.run) {
      setText("");
      typed.command.run(commandContext, typed.rest);
      return;
    }
    const taken = [...(agent?.commands ?? []), ...found, ...allSkills];
    const problem =
      !taken.some((x) => `/${x.name}` === text.trim()) && notNow(text, commandContext);
    if (problem) {
      toast.info(problem);
      return;
    }
    const value = typed?.command.prompt?.(typed.rest) ?? text.trim();
    const attached = attach.items;
    if ((!value && !attached.length) || sending) return;
    const images = attached.flatMap((a) =>
      a.kind === "image" ? [{ mediaType: a.mediaType, data: a.data, name: a.name }] : [],
    );
    if (images.length && model && !model.caps.vision) {
      toast.error(
        `${model.label} can't see images. Pick a model with vision, or remove the image.`,
      );
      return;
    }
    const files = attached.flatMap((a) =>
      a.kind === "file" ? [{ name: a.name, content: a.content }] : [],
    );
    if (running && chat && asked && !attached.length) {
      setText("");
      await ipc.resolveApproval(asked.id, replyTo(asked, value)).catch((e) => {
        setText(value);
        toast.error(errorMessage(e));
      });
      return;
    }
    if (running && chat) {
      useChats.getState().queue(chat.id, { text: value, images, files });
      setText("");
      attach.clear();
      return;
    }
    setSending(true);
    window.dispatchEvent(new Event("zown:latest"));
    setText("");
    attach.clear();
    const ok = await sendMessage(value, { images, files });
    if (!ok) {
      setText(value);
      attach.restore(attached);
    }
    setSending(false);
  };

  sendRef.current = send;

  const speak = useCallback(() => {
    const speech = useSpeech.getState();
    if (speech.phase !== "off") {
      if (speech.key === key) speech.finish();
      else speech.cancel();
      return;
    }
    const el = ta.current;
    el?.focus();
    void speech.start(key, el?.selectionEnd ?? 0);
  }, [key]);
  useEffect(() => {
    window.addEventListener("zown:voice", speak);
    return () => window.removeEventListener("zown:voice", speak);
  }, [speak]);

  const attach = useAttachments({
    onFolder: async (path) => {
      const p = await useChats.getState().addProject(path);
      if (!p) return;
      if (chat) {
        if (!chat.projectIds.includes(p.id))
          void patchChat(chat.id, { projectIds: [...chat.projectIds, p.id] });
      } else if (!draft.projectIds.includes(p.id)) {
        setDraft({ projectIds: [...draft.projectIds, p.id] });
      }
      toast.success(`Added ${p.name} as a project and attached it`);
    },
  });

  const begin = async (kind: MediaKind, from?: Attached) => {
    const pictures = from ? 1 : attach.items.filter((a) => a.kind === "image").length;
    if (!(await useMedia.getState().begin(key, kind, pictures > 0))) return;
    if (from) attach.restore([from]);
    requestAnimationFrame(() => ta.current?.focus());
  };
  beginRef.current = begin;

  const editQueued = (id?: string) => {
    if (!chat) return;
    const list = useDrafts.getState().queue[chat.id] ?? [];
    const last = id ?? list[list.length - 1]?.id;
    const item = last ? useChats.getState().unqueue(chat.id, last) : undefined;
    if (!item) return;
    const before = text.trimEnd();
    setText(before ? `${before}\n\n${item.text}` : item.text);
    if (item.create) useMedia.setState((s) => ({ orders: { ...s.orders, [key]: item.create } }));
    attach.restore([
      ...attach.items,
      ...item.images.map((x) => ({
        kind: "image" as const,
        name: x.name ?? "image",
        mediaType: x.mediaType,
        data: x.data,
        size: Math.round(x.data.length * 0.75),
      })),
      ...item.files.map((x) => ({
        kind: "file" as const,
        name: x.name,
        content: x.content,
        size: x.content.length,
        truncated: false,
      })),
    ]);
    ta.current?.focus();
  };

  const allowed = model?.efforts ?? EFFORTS;

  return (
    <div className="relative w-full max-w-[calc(var(--col)-52px)]">
      <VoiceSetup onReady={speak} />
      <SuggestMenu
        open={mentionOpen}
        items={suggestions}
        active={mentionIdx}
        icon={slash ? Sparkles : FileText}
        empty={
          slash
            ? allSkills.length === 0
              ? "No command matches. Skills you import show up here too."
              : "No command or skill matches."
            : projectIds.length === 0
              ? "Attach a project to mention its files."
              : "No matching files."
        }
        below={variant === "hero"}
        onHover={setMentionIdx}
        onPick={pickMention}
      />
      <div className="@container relative rounded-panel bg-surface-2 shadow-[0_0_0_1px_var(--line-2)] transition-shadow duration-150 focus-within:shadow-[0_0_0_1px_var(--line-3)]">
        <DropHint show={attach.dragging} />
        <div className="flex flex-col">
          {top}
          <VoiceBar id={key} />
          {chat && <LaterBar chat={chat} />}
          {chat && <WatchBar chat={chat} />}
          {chat && <Queue chat={chat} onEdit={editQueued} />}
          {order && (
            <CreateBar
              id={key}
              order={order}
              fromPicture={attach.items.some((a) => a.kind === "image")}
              follows={!!from}
              steady={studio}
            />
          )}
          {studio && noMakers && <NoMakers />}
          {studio && order && attach.items.length === 0 && (
            <ContinueStrip
              id={key}
              made={made}
              from={from}
              changes={!!maker?.edits || order.kind === "video"}
              maker={maker?.name}
            />
          )}
          {modelRef && !order && !studio && (
            <LimitNotice
              current={modelRef}
              onPick={(m) => (chat ? patchChat(chat.id, { model: m }) : setDraft({ model: m }))}
            />
          )}
          <AttachmentStrip
            items={attach.items}
            onRemove={attach.remove}
            imagesUnsupported={
              order
                ? maker && !maker.edits
                  ? `${maker.name} can't work from an image`
                  : undefined
                : model && !model.caps.vision
                  ? `${model.label} can't see images`
                  : undefined
            }
          />
          <textarea
            ref={ta}
            data-composer
            rows={1}
            style={{ outline: "none" }}
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              syncMention(e.target.value, e.target.selectionStart);
            }}
            onSelect={(e) => syncMention(e.currentTarget.value, e.currentTarget.selectionStart)}
            onBlur={closeSuggest}
            onPaste={(e) => void attach.onPaste(e)}
            onKeyDown={(e) => {
              if (mentionOpen) {
                const n = suggestions.length;
                if (e.key === "ArrowDown" && n > 0) {
                  e.preventDefault();
                  setMentionIdx((i) => (i + 1) % n);
                  return;
                }
                if (e.key === "ArrowUp" && n > 0) {
                  e.preventDefault();
                  setMentionIdx((i) => (i - 1 + n) % n);
                  return;
                }
                if ((e.key === "Enter" || e.key === "Tab") && n > 0) {
                  e.preventDefault();
                  const { value } = suggestions[Math.min(mentionIdx, n - 1)];
                  const whole = slash !== null && text === `/${value}`;
                  if (
                    whole &&
                    e.key === "Enter" &&
                    !commands.some((c) => c.name === value && c.create)
                  ) {
                    closeSuggest();
                    void send();
                  } else pickMention(value);
                  return;
                }
                if (e.key === "Escape") {
                  e.preventDefault();
                  closeSuggest();
                  return;
                }
              }
              if (e.key === "Escape" && useSpeech.getState().key === key) {
                e.preventDefault();
                useSpeech.getState().cancel();
                return;
              }
              if (e.key === "Tab" && e.shiftKey) {
                e.preventDefault();
                const next = agent && nextAgentMode(agent, agentChoices);
                if (agent && next)
                  void useAgents.getState().choose(agent.providerId, next[0], next[1], chat?.id);
                if (!external) setMode(nextMode(mode, model?.providerKind));
                return;
              }
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                void send();
              } else if (e.key === "ArrowUp" && !text && !attach.items.length) {
                if (!chat || !useDrafts.getState().queue[chat.id]) return;
                e.preventDefault();
                editQueued();
              } else if (e.key === "Escape" && order && !studio) {
                e.preventDefault();
                useMedia.getState().end(key);
              } else if (e.key === "Escape" && running && chat) {
                e.preventDefault();
                stop(chat.id);
              }
            }}
            placeholder={
              order
                ? orderHint(order, attach.items.length > 0, !!from)
                : studio
                  ? "Describe an image or a video"
                  : asked
                    ? asked.name === "native_plan"
                      ? "Say what should change in the plan"
                      : "Write your answer, or pick one above"
                    : running
                      ? run?.status === "running"
                        ? "Write the next message. It goes out when this is done"
                        : "Write the next message. It goes in after the current step"
                      : workflow
                        ? "Describe what the workflow should get done"
                        : planWaits
                          ? "Reply to change the plan, or go on above"
                          : external
                            ? `Ask ${agent?.name ?? "the agent"} anything. Type @ to mention a file, / for commands`
                            : MODE_PLACEHOLDER[mode]
            }
            className={cn(
              "field-sizing-content max-h-[40vh] w-full resize-none bg-transparent px-3.5 pt-3 text-chat text-fg outline-none placeholder:text-fg-4 focus-visible:outline-none",
              variant === "hero"
                ? "min-h-[84px]"
                : "min-h-[44px] placeholder-shown:overflow-hidden placeholder-shown:text-ellipsis placeholder-shown:whitespace-nowrap",
            )}
          />
          <div className="flex items-center gap-0.5 px-1.5 pt-1 pb-1.5">
            <Tip label="Attach files or images" side="top">
              <button
                type="button"
                aria-label="Attach"
                onClick={() => void attach.pick()}
                className="grid size-7 shrink-0 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
              >
                <Paperclip className="size-4" strokeWidth={1.8} />
              </button>
            </Tip>
            <VoiceButton id={key} onToggle={speak} />
            {studio ? <HelperMenu /> : <CreateMenu onPick={(kind) => void begin(kind)} />}
            {making ? null : modelRef ? (
              <ModelPicker
                value={modelRef}
                onChange={(m) => (chat ? patchChat(chat.id, { model: m }) : setDraft({ model: m }))}
              />
            ) : (
              <button
                type="button"
                onClick={() => openSettings("providers")}
                className="flex h-7 items-center gap-1.5 rounded-ctl px-2 text-ui text-iris transition-colors hover:bg-glass-2"
              >
                Connect a model
              </button>
            )}
            {!making && model?.caps.thinking && (
              <EffortControl
                value={effort}
                allowed={allowed}
                onChange={(e) =>
                  chat ? patchChat(chat.id, { effort: e }) : setDraft({ effort: e })
                }
              />
            )}
            {!making && (
              <ApprovalMenu
                value={approval}
                unasked={agent?.unasked ? agent.name : undefined}
                onChange={(a) =>
                  chat ? patchChat(chat.id, { approvalMode: a }) : setDraft({ approvalMode: a })
                }
              />
            )}
            {!making && agent && <AgentOptions agent={agent} chatId={chat?.id} />}
            {!making && modelRef && !external && !workflow && (
              <ModeControl
                mode={mode}
                config={chat ? (chat.architectConfig ?? undefined) : draft.architectConfig}
                builder={modelRef}
                onChange={(patch) => (chat ? patchChat(chat.id, patch) : setDraft(patch))}
              />
            )}

            {!making && modelRef && <WorkflowPicker />}
            {!making && chat && mode !== "native" && !external && <ChatSkills chat={chat} />}
            <div className="flex-1" />
            {!making && model && <PlanChip providerId={model.providerId} />}
            {!making && model && model.contextWindow > 0 && (
              <ContextControl chat={chat} model={model} used={context} busy={running} />
            )}
            {running && chat && (
              <RunClock
                chatId={chat.id}
                className="mx-1.5 hidden shrink-0 text-ui text-fg-2 @[620px]:inline"
              />
            )}
            {running && chat && (
              <Tip label="Stop" keys={["Esc"]} side="top">
                <button
                  type="button"
                  onClick={() => stop(chat.id)}
                  aria-label="Stop"
                  className="grid size-8 shrink-0 place-items-center rounded-ctl bg-glass-2 text-fg transition-colors hover:bg-[var(--line-3)]"
                >
                  <Square className="size-3 fill-current" />
                </button>
              </Tip>
            )}
            {(!running || text.trim() || attach.items.length > 0) && (
              <Tip
                label={running && !asked ? "Send when this is done" : "Send"}
                keys={["↵"]}
                side="top"
              >
                <button
                  type="button"
                  onClick={() => void send()}
                  disabled={(!text.trim() && (!!order || !attach.items.length)) || sending}
                  aria-label={running && !asked ? "Send when this is done" : "Send"}
                  className="accent-fill ml-1 grid size-8 shrink-0 place-items-center rounded-ctl transition-[background-color,opacity] hover:bg-[color-mix(in_oklab,var(--iris)_86%,var(--fg))] disabled:bg-glass-2 disabled:text-fg-4"
                >
                  {running && !asked ? (
                    <ListPlus className="size-4" strokeWidth={2.2} />
                  ) : (
                    <ArrowUp className="size-4" strokeWidth={2.4} />
                  )}
                </button>
              </Tip>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

function toGetModels() {
  useUi.setState({ view: "models", modelsTab: "media" });
}

function NoMakers() {
  return (
    <div className="flex items-center gap-2 border-b border-line py-1.5 pr-1.5 pl-3.5 text-ui text-fg-2">
      There's no model for images or videos yet.
      <button
        type="button"
        onClick={toGetModels}
        className="ml-auto h-7 rounded-ctl px-2 text-iris transition-colors hover:bg-glass-2"
      >
        Choose one
      </button>
    </div>
  );
}

function orderHint(order: MediaRequest, fromPicture: boolean, follows: boolean): string {
  if (follows && !fromPicture)
    return order.kind === "video"
      ? "Say what should happen, or what to change"
      : "Say what to change, like “good, but at night”";
  if (order.kind === "video")
    return fromPicture
      ? "Describe how the image should move"
      : "Describe what happens in the video";
  return fromPicture ? "Say what should change in the image" : "Describe the image";
}

const APPROVAL: Record<ApprovalMode, { label: string; hint: string; icon: typeof ShieldCheck }> = {
  ask: { label: "Ask first", hint: "Approve every file change and command", icon: ShieldCheck },
  auto_edit: {
    label: "Auto-edit",
    hint: "Edit files freely, ask before commands",
    icon: ShieldCheck,
  },
  full_auto: { label: "Full auto", hint: "Run everything without asking", icon: Zap },
};

function ApprovalMenu({
  value,
  unasked,
  onChange,
}: {
  value: ApprovalMode;
  unasked?: string;
  onChange: (m: ApprovalMode) => void;
}) {
  const cur = APPROVAL[value];
  const Icon = cur.icon;
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          aria-label={`Approvals: ${cur.label}`}
          title={cur.hint}
          className={cn(
            "flex h-7 shrink-0 items-center gap-1.5 rounded-ctl px-2 text-ui whitespace-nowrap transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2",
            value === "full_auto" ? "text-amber" : "text-fg-3",
          )}
        >
          <Icon className="size-3.5 shrink-0" strokeWidth={1.8} />
          <span className="hidden @[520px]:inline">{cur.label}</span>
        </button>
      </MenuTrigger>
      <MenuContent side="top" className="w-[270px]">
        <MenuLabel>Approvals for this chat</MenuLabel>
        <MenuRadioGroup value={value} onValueChange={(v) => onChange(v as ApprovalMode)}>
          {(Object.keys(APPROVAL) as ApprovalMode[]).map((k) => (
            <MenuRadioItem key={k} value={k} className="h-auto items-start py-2">
              <div className="flex flex-col gap-0.5">
                <span className="text-fg">{APPROVAL[k].label}</span>
                <span className="text-2xs text-fg-3">{APPROVAL[k].hint}</span>
              </div>
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
        {unasked && (
          <p className="mx-1 mt-1 border-t border-line px-1 pt-2 pb-1 text-2xs leading-relaxed text-amber">
            {unasked} has acted without asking. It decides itself when to ask, so check its own
            settings.
          </p>
        )}
      </MenuContent>
    </Menu>
  );
}

function LimitNotice({ current, onPick }: { current: ModelRef; onPick: (m: ModelRef) => void }) {
  const account = usePlanAccount(current.providerId);
  const accounts = usePlan((s) => s.accounts);
  const models = useChats((s) => s.models);
  const providers = useChats((s) => s.providers);
  const usage = account?.status.usage;
  const paused = !!account?.mismatch;
  const rules = useLimits((s) => s.rules);
  const openSettings = useUi((s) => s.openSettings);
  const blocked = usageBlocked(usage);
  const standIn = useStandIn(current, rules.on && !paused && blocked ? rules : null);
  if (!account || (!paused && !blocked)) return null;
  const full = usage?.windows.find((w) => w.used >= 1) ?? tightest(usage);
  const reset = full ? resetLabel(full) : null;
  const others = alternatives(
    current,
    models,
    providers,
    (id) => usageBlocked(accounts.find((a) => a.id === id)?.status.usage),
    2,
  );
  return (
    <div
      role="status"
      className="flex flex-wrap items-center gap-x-2 gap-y-1.5 border-b border-line px-3.5 py-2 text-2xs text-amber"
    >
      <span className="min-w-0">
        {paused
          ? `${account.name} needs to be signed in again. Open Settings, then Providers.`
          : `${account.name} has reached its plan limit${reset ? `, ${reset}` : ""}.`}
        {standIn && ` ${standIn} takes over until then.`}
        {!standIn && !paused && rules.on && " Nobody in your list can take over."}
      </span>
      {!paused && (
        <button
          type="button"
          onClick={() => openSettings("limits")}
          className="order-last h-6 rounded-[5px] px-1.5 text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
        >
          {rules.on ? (standIn ? "Change" : "Set up who takes over") : "Switch by itself next time"}
        </button>
      )}
      {(standIn ? [] : others).map(({ provider, model }) => (
        <button
          key={provider.id}
          type="button"
          onClick={() => onPick({ providerId: provider.id, modelId: model.modelId })}
          className="flex h-6 items-center gap-1.5 rounded-[5px] bg-glass-2 px-2 text-fg transition-colors hover:bg-[var(--line-3)]"
        >
          Use {model.label}
          <span className="max-w-[150px] truncate text-fg-3">{provider.name}</span>
        </button>
      ))}
    </div>
  );
}

function useStandIn(current: ModelRef, rules: LimitRules | null): string | null {
  const models = useChats((s) => s.models);
  const providers = useChats((s) => s.providers);
  const accounts = usePlan((s) => s.accounts);
  const [found, setFound] = useState<ModelRef | null>(null);
  const { providerId, modelId } = current;
  // biome-ignore lint/correctness/useExhaustiveDependencies: new usage numbers can change the answer
  useEffect(() => {
    let live = true;
    setFound(null);
    if (rules && inTauri)
      ipc
        .standIn({ providerId, modelId })
        .then((m) => live && setFound(m))
        .catch(() => {});
    return () => {
      live = false;
    };
  }, [providerId, modelId, rules, accounts]);
  if (!found) return null;
  const label = findModel(models, found)?.label ?? found.modelId;
  const name = providers.find((p) => p.id === found.providerId)?.name;
  return name ? `${label} on ${name}` : label;
}

function PlanChip({ providerId }: { providerId: string }) {
  const account = usePlanAccount(providerId);
  const openSettings = useUi((s) => s.openSettings);
  const usage = account?.status.usage;
  const top = tightest(usage);
  if (!account || !usage || !top) return null;
  const blocked = usageBlocked(usage);
  const shown = usage.windows.filter((w) => /^This (session|week)$/.test(w.label));
  if (!shown.includes(top)) shown.push(top);
  const lines = usage.windows.map(leftLine);
  return (
    <Tip
      side="top"
      label={
        <span className="flex flex-col gap-0.5 py-0.5">
          <span className="text-fg">
            {account.name}
            {blocked ? ", limit reached" : ""}
          </span>
          {lines.map((line) => (
            <span key={line} className="font-normal text-fg-3">
              {line}
            </span>
          ))}
          {checkedLabel(usage) && (
            <span className="font-normal text-fg-4">{checkedLabel(usage)}</span>
          )}
        </span>
      }
    >
      <button
        type="button"
        onClick={() => openSettings("providers")}
        aria-label={`Plan limits. ${lines.join(". ")}`}
        className="mr-0.5 hidden h-7 shrink-0 items-center gap-3 rounded-ctl @[470px]:flex px-1.5 text-2xs whitespace-nowrap text-fg-3 tabular-nums transition-colors hover:bg-glass-2 hover:text-fg-2"
      >
        {shown.map((w) => (
          <span
            key={w.label}
            className={cn("items-center gap-1.5", w === top ? "flex" : "hidden @[940px]:flex")}
          >
            <span className="hidden @[700px]:inline">{windowName(w.label)}</span>
            <Meter
              value={1 - w.used}
              tone={meterTone(w.used, blocked && w.used >= 1)}
              className="hidden w-7 @[820px]:block"
            />
            {percentLeft(w)}% left
          </span>
        ))}
      </button>
    </Tip>
  );
}
