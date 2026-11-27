// Settings › Automations: the user's WHEN / IF / THEN rules. A list you can
// switch on and off, a few to start from, and an editor that reads like a
// sentence. Rust checks every rule again before saving.

import { createSignal, For, Index, onCleanup, onMount, Show, type JSX } from "solid-js";
import { automationsBridge, on, type Condition, type Rule, type RuleAction, type Trigger } from "../shared/bridge";
import type { SettingsStore } from "./store";
import { Button, Group, Page, Row, Select, Toggle } from "./controls";
import { FeatureOff } from "./pages";
import {
  ACTIONS,
  actionText,
  alreadyHas,
  CONDITIONS,
  conditionText,
  defaultAction,
  defaultCondition,
  defaultTrigger,
  newId,
  problem,
  PROVIDERS,
  ruleText,
  templates,
  TRIGGERS,
  usesBattery,
  VIEWS,
  weekdayNames,
  type Fmt,
} from "./rules";

type P = { store: SettingsStore };

export function AutomationsPage(props: P): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  const fmt = () => props.store.catalog();
  // A desktop PC has no battery: its rules and templates aren't offered there.
  const portable = () => props.store.snap()?.device.kind !== "desktop";
  const [rules, setRules] = createSignal<Rule[]>([]);
  const [lastRuns, setLastRuns] = createSignal<Record<string, number>>({});
  const [editing, setEditing] = createSignal<Rule | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  // The templates to offer: for this PC, and not added already.
  const offered = () => templates(t).filter((r) => (portable() || !usesBattery(r)) && !alreadyHas(rules(), r));

  const load = async () => {
    const p = await automationsBridge.get();
    if (p) {
      setRules(p.rules);
      setLastRuns(p.lastRuns);
    }
  };
  onMount(() => void load());
  const stop = on<{ id: string }>("astra://automations-ran", () => void load());
  onCleanup(() => void stop.then((f) => f()));

  const save = async (next: Rule[]) => {
    setError(null);
    const before = rules();
    setRules(next);
    const r = await automationsBridge.set(next);
    if (r.ok) {
      setRules(r.value.rules);
      setLastRuns(r.value.lastRuns);
      return true;
    }
    setRules(before);
    setError(r.error === "not in ASTRA" ? null : t("automations.saveFailed"));
    return r.error === "not in ASTRA";
  };

  const ago = (ms: number | undefined) => (ms ? props.store.catalog().ago(ms) : null);

  return (
    <Show
      when={editing()}
      fallback={
        <Page title={t("automations.title")} subtitle={t("automations.subtitle")}>
          <FeatureOff store={props.store} feature="automations" />
          <Show when={error()}>
            <div class="banner" data-kind="error">
              {error()}
            </div>
          </Show>
          <Show when={rules().length > 0}>
            <Group>
              <For each={rules()}>
                {(r) => (
                  <div class="row rule-row">
                    <button class="rule-open" onClick={() => setEditing(structuredClone(r))}>
                      <span class="row-label">{r.name}</span>
                      <span class="row-description">{ruleText(r, t, fmt())}</span>
                      <Show when={ago(lastRuns()[r.id])}>
                        {(when) => <span class="rule-last">{t("automations.lastRun", { when: when() })}</span>}
                      </Show>
                    </button>
                    <Toggle
                      label={r.name}
                      checked={r.enabled}
                      onChange={(v) => void save(rules().map((x) => (x.id === r.id ? { ...x, enabled: v } : x)))}
                    />
                  </div>
                )}
              </For>
            </Group>
          </Show>
          <div class="page-actions">
            <Button
              kind="primary"
              onClick={() =>
                setEditing({ id: newId(), name: "", enabled: true, when: defaultTrigger("mediaStarted"), if: [], then: [defaultAction("doNotDisturb")] })
              }
            >
              {t("automations.new")}
            </Button>
          </div>
          {/* Templates not added yet (one added is not offered again). */}
          <Show when={offered().length > 0}>
          <Group title={t("automations.startFrom")}>
            <For each={offered()}>
              {(tpl) => (
                <div class="row rule-row">
                  <div class="row-text">
                    <div class="row-label">{tpl.name}</div>
                    <div class="row-description">{ruleText(tpl, t, fmt())}</div>
                  </div>
                  <Button onClick={() => void save([...rules(), { ...tpl, id: newId() }])}>{t("automations.add")}</Button>
                </div>
              )}
            </For>
          </Group>
          </Show>
          <p class="page-note">{t("automations.note")}</p>
        </Page>
      }
    >
      {(rule) => (
        <Editor
          t={t}
          fmt={fmt()}
          rule={rule()}
          isNew={!rules().some((r) => r.id === rule().id)}
          portable={portable()}
          onCancel={() => {
            setEditing(null);
            setError(null);
          }}
          onSave={async (r) => {
            const exists = rules().some((x) => x.id === r.id);
            const ok = await save(exists ? rules().map((x) => (x.id === r.id ? r : x)) : [...rules(), r]);
            if (ok) setEditing(null);
            return ok;
          }}
          onDelete={async (id) => {
            if (await save(rules().filter((x) => x.id !== id))) setEditing(null);
          }}
          onTry={async (id) => {
            const r = await automationsBridge.run(id);
            if (!r.ok && r.error !== "not in ASTRA") setError(t("automations.tryFailed"));
          }}
          error={error()}
        />
      )}
    </Show>
  );
}

type Tr = (k: string, a?: Record<string, string>) => string;

function Editor(props: {
  t: Tr;
  fmt: Fmt;
  rule: Rule;
  isNew: boolean;
  portable: boolean;
  error: string | null;
  onCancel: () => void;
  onSave: (r: Rule) => Promise<boolean>;
  onDelete: (id: string) => Promise<void>;
  onTry: (id: string) => Promise<void>;
}): JSX.Element {
  const t = props.t;
  const [rule, setRule] = createSignal<Rule>(props.rule);
  const [saved, setSaved] = createSignal(!props.isNew);
  const patch = (p: Partial<Rule>) => setRule((r) => ({ ...r, ...p }));
  const bad = () => problem(rule());

  return (
    <Page title={props.isNew ? t("automations.newTitle") : rule().name || t("automations.untitled")}>
      <Show when={props.error}>
        <div class="banner" data-kind="error">
          {props.error}
        </div>
      </Show>
      <Group>
        <div class="row">
          <input
            class="field field-text"
            placeholder={t("automations.namePlaceholder")}
            maxLength={60}
            value={rule().name}
            onInput={(e) => patch({ name: e.currentTarget.value })}
          />
        </div>
      </Group>

      <Group title={t("automations.whenTitle")}>
        <Row label={t("automations.whenLabel")}>
          <Select
            label={t("automations.whenLabel")}
            value={rule().when.kind}
            options={TRIGGERS.filter((k) => props.portable || k !== "batteryBelow" || rule().when.kind === k).map((k) => ({
              value: k,
              label: t(`automations.when.${k}`),
            }))}
            onChange={(k) => patch({ when: defaultTrigger(k) })}
          />
        </Row>
        <TriggerParams t={t} fmt={props.fmt} when={rule().when} set={(w) => patch({ when: w })} />
      </Group>

      <Group title={t("automations.ifTitle")} note={rule().if.length === 0 ? t("automations.ifNone") : undefined}>
        <Index each={rule().if}>
          {(c, i) => (
            <Step
              t={t}
              onRemove={() => patch({ if: rule().if.filter((_, j) => j !== i) })}
              select={
                <Select
                  label={t("automations.ifTitle")}
                  value={c().kind}
                  options={CONDITIONS.filter((k) => props.portable || k !== "charging" || c().kind === k).map((k) => ({
                    value: k,
                    label: t(`automations.if.${k}.label`),
                  }))}
                  onChange={(k) => patch({ if: rule().if.map((x, j) => (j === i ? defaultCondition(k) : x)) })}
                />
              }
            >
              <ConditionParams t={t} fmt={props.fmt} c={c()} set={(n) => patch({ if: rule().if.map((x, j) => (j === i ? n : x)) })} />
            </Step>
          )}
        </Index>
        <Show when={rule().if.length < 8}>
          <div class="row row-actions">
            <Button onClick={() => patch({ if: [...rule().if, defaultCondition("between")] })}>{t("automations.addCondition")}</Button>
          </div>
        </Show>
      </Group>

      <Group title={t("automations.thenTitle")}>
        <Index each={rule().then}>
          {(a, i) => (
            <Step
              t={t}
              onRemove={rule().then.length > 1 ? () => patch({ then: rule().then.filter((_, j) => j !== i) }) : undefined}
              select={
                <Select
                  label={t("automations.thenTitle")}
                  value={a().kind}
                  options={ACTIONS.map((k) => ({ value: k, label: t(`automations.then.${k}.label`) }))}
                  onChange={(k) => patch({ then: rule().then.map((x, j) => (j === i ? defaultAction(k) : x)) })}
                />
              }
            >
              <ActionParams t={t} a={a()} set={(n) => patch({ then: rule().then.map((x, j) => (j === i ? n : x)) })} />
            </Step>
          )}
        </Index>
        <Show when={rule().then.length < 8}>
          <div class="row row-actions">
            <Button onClick={() => patch({ then: [...rule().then, defaultAction("notify")] })}>{t("automations.addAction")}</Button>
          </div>
        </Show>
      </Group>

      <div class="rule-preview">{ruleText(rule(), t, props.fmt)}</div>

      <div class="page-actions">
        <Show when={!props.isNew}>
          <Button kind="danger" onClick={() => void props.onDelete(rule().id)}>
            {t("automations.delete")}
          </Button>
        </Show>
        <span class="spacer" />
        <Show when={saved()}>
          <Button onClick={() => void props.onTry(rule().id)}>{t("automations.try")}</Button>
        </Show>
        <Button onClick={props.onCancel}>{t("automations.cancel")}</Button>
        <Button
          kind="primary"
          disabled={bad() !== null}
          onClick={() => void props.onSave(rule()).then((ok) => ok && setSaved(true))}
        >
          {t("automations.save")}
        </Button>
      </div>
      <Show when={bad()}>{(part) => <p class="page-note">{t(`automations.problem.${part()}`)}</p>}</Show>
    </Page>
  );
}

/** One condition or action: what it is, its details, and a remove button. */
function Step(props: { t: Tr; select: JSX.Element; children: JSX.Element; onRemove?: () => void }): JSX.Element {
  return (
    <div class="row step">
      <div class="step-main">
        {props.select}
        {props.children}
      </div>
      <Show when={props.onRemove}>
        <button class="step-remove" aria-label={props.t("automations.remove")} title={props.t("automations.remove")} onClick={() => props.onRemove?.()}>
          ×
        </button>
      </Show>
    </div>
  );
}

function Days(props: { fmt: Fmt; days: number[]; set: (d: number[]) => void }): JSX.Element {
  const names = () => weekdayNames(props.fmt.tag, "narrow");
  const full = () => weekdayNames(props.fmt.tag, "long");
  const toggle = (d: number) =>
    props.set(props.days.includes(d) ? props.days.filter((x) => x !== d) : [...props.days, d].sort((a, b) => a - b));
  return (
    <div class="days">
      <For each={[1, 2, 3, 4, 5, 6, 7]}>
        {(d) => (
          <button class="day" data-on={props.days.includes(d) ? "" : undefined} aria-pressed={props.days.includes(d)}
            aria-label={full()[d - 1]}
            title={full()[d - 1]}
            onClick={() => toggle(d)}
          >
            {names()[d - 1]}
          </button>
        )}
      </For>
    </div>
  );
}

function Time(props: { value: string; label: string; set: (v: string) => void }): JSX.Element {
  return <input class="field field-time" type="time" aria-label={props.label} value={props.value} onInput={(e) => props.set(e.currentTarget.value)} />;
}

function TriggerParams(props: { t: Tr; fmt: Fmt; when: Trigger; set: (w: Trigger) => void }): JSX.Element {
  const t = props.t;
  return (
    <>
      <Show when={props.when.kind === "at" && props.when}>
        {(w) => (
          <>
            <Row label={t("automations.timeLabel")}>
              <Time label={t("automations.timeLabel")} value={w().time} set={(time) => props.set({ ...w(), time })} />
            </Row>
            <Row label={t("automations.daysLabel")} description={t("automations.daysHint")}>
              <Days fmt={props.fmt} days={w().days} set={(days) => props.set({ ...w(), days })} />
            </Row>
          </>
        )}
      </Show>
      <Show when={props.when.kind === "batteryBelow" && props.when}>
        {(w) => (
          <Row label={t("automations.percentLabel")}>
            <Select
              label={t("automations.percentLabel")}
              value={String(w().percent)}
              options={["10", "15", "20", "30", "40", "50"].map((v) => ({ value: v, label: props.fmt.percent(Number(v)) }))}
              onChange={(v) => props.set({ ...w(), percent: Number(v) })}
            />
          </Row>
        )}
      </Show>
      <Show when={props.when.kind === "integration" && props.when}>
        {(w) => (
          <Row label={t("automations.providerLabel")}>
            <Select
              label={t("automations.providerLabel")}
              value={w().provider ?? "any"}
              options={[{ value: "any", label: t("automations.anyProvider") }, ...Object.entries(PROVIDERS).map(([value, label]) => ({ value, label }))]}
              onChange={(v) => props.set({ ...w(), provider: v === "any" ? null : v })}
            />
          </Row>
        )}
      </Show>
    </>
  );
}

function ConditionParams(props: { t: Tr; fmt: Fmt; c: Condition; set: (c: Condition) => void }): JSX.Element {
  const t = props.t;
  const c = () => props.c;
  return (
    <Show
      when={c().kind === "between" || c().kind === "days"}
      fallback={
        <Select
          label={conditionText(c(), t, props.fmt)}
          value={"on" in c() && (c() as { on: boolean }).on ? "on" : "off"}
          options={[
            { value: "on", label: t(`automations.if.${c().kind}.on`) },
            { value: "off", label: t(`automations.if.${c().kind}.off`) },
          ]}
          onChange={(v) => props.set({ ...(c() as Extract<Condition, { on: boolean }>), on: v === "on" })}
        />
      }
    >
      <Show
        when={c().kind === "between" && (c() as Extract<Condition, { kind: "between" }>)}
        fallback={
          <Days
            fmt={props.fmt}
            days={(c() as Extract<Condition, { kind: "days" }>).days ?? []}
            set={(days) => props.set({ kind: "days", days })}
          />
        }
      >
        {(b) => (
          <span class="step-inline">
            <Time label={t("automations.from")} value={b().from} set={(from) => props.set({ ...b(), from })} />
            <span class="step-word">{t("automations.and")}</span>
            <Time label={t("automations.to")} value={b().to} set={(to) => props.set({ ...b(), to })} />
          </span>
        )}
      </Show>
    </Show>
  );
}

function ActionParams(props: { t: Tr; a: RuleAction; set: (a: RuleAction) => void }): JSX.Element {
  const t = props.t;
  const a = () => props.a;
  return (
    <>
      <Show when={a().kind === "doNotDisturb" && (a() as Extract<RuleAction, { kind: "doNotDisturb" }>)}>
        {(d) => (
          <Select
            label={actionText(d(), t)}
            value={d().on ? "on" : "off"}
            options={[
              { value: "on", label: t("automations.then.dnd.on") },
              { value: "off", label: t("automations.then.dnd.off") },
            ]}
            onChange={(v) => props.set({ kind: "doNotDisturb", on: v === "on" })}
          />
        )}
      </Show>
      <Show when={a().kind === "media" && (a() as Extract<RuleAction, { kind: "media" }>)}>
        {(m) => (
          <Select
            label={actionText(m(), t)}
            value={m().command}
            options={(["toggle", "next", "previous"] as const).map((c) => ({ value: c, label: t(`automations.then.media.${c}`) }))}
            onChange={(command) => props.set({ kind: "media", command })}
          />
        )}
      </Show>
      <Show when={a().kind === "show" && (a() as Extract<RuleAction, { kind: "show" }>)}>
        {(s) => (
          <Select
            label={actionText(s(), t)}
            value={s().view}
            options={VIEWS.map((v) => ({ value: v, label: t(`automations.views.${v}`) }))}
            onChange={(view) => props.set({ kind: "show", view })}
          />
        )}
      </Show>
      <Show when={a().kind === "notify" && (a() as Extract<RuleAction, { kind: "notify" }>)}>
        {(n) => (
          <input
            class="field field-text"
            maxLength={140}
            placeholder={t("automations.notifyPlaceholder")}
            value={n().text}
            onInput={(e) => props.set({ kind: "notify", text: e.currentTarget.value })}
          />
        )}
      </Show>
      <Show when={a().kind === "openUrl" && (a() as Extract<RuleAction, { kind: "openUrl" }>)}>
        {(u) => (
          <input
            class="field"
            type="url"
            spellcheck={false}
            placeholder="https://"
            value={u().url}
            onInput={(e) => props.set({ kind: "openUrl", url: e.currentTarget.value.trim() })}
          />
        )}
      </Show>
    </>
  );
}
