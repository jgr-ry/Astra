// Settings › La isla › Archivos (ADR 0026): the tray, and which folders the
// Files page lists. Downloads and Screenshots keep their switches in Features
// (each setting has one home, ADR 0011).

import { createSignal, For, Show, type JSX } from "solid-js";
import { DEFAULT_FILES, filesSettingsBridge, NOT_IN_ASTRA, type FilesSettings } from "../shared/bridge";
import { Button, Group, keepingFocus, Page, Row, Toggle } from "./controls";
import type { SettingsStore } from "./store";

export function FilesPage(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.store.catalog().t(`settings.files.${k}`, a);
  const files = () => props.store.snap()!.general.files ?? DEFAULT_FILES;
  const set = (patch: Partial<FilesSettings>) => void props.store.update("general", { files: { ...files(), ...patch } });
  const [problem, setProblem] = createSignal<string | null>(null);
  const name = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  const add = async () => {
    setProblem(null);
    const r = await filesSettingsBridge.addFolder();
    if (!r.ok && r.error !== NOT_IN_ASTRA) setProblem(t(r.error === "full" ? "foldersFull" : "folderFailed"));
    await props.store.refresh();
  };
  return (
    <Page title={t("title")} subtitle={t("subtitle")}>
      <Group title={t("trayTitle")}>
        <Row label={t("tray")} description={t("trayHint")} info={t("trayInfo")}>
          <Toggle label={t("tray")} checked={files().tray} onChange={(tray) => set({ tray })} />
        </Row>
        <Row label={t("trayEmpties")} description={t("trayEmptiesHint")} disabled={!files().tray}>
          <Toggle label={t("trayEmpties")} checked={files().trayEmpties} disabled={!files().tray} onChange={(trayEmpties) => set({ trayEmpties })} />
        </Row>
      </Group>
      <Group title={t("recentTitle")} note={t("recentNote")}>
        <Row label={t("openOnDownload")} description={t("openOnDownloadHint")} disabled={!props.store.snap()!.features.downloads}>
          <Toggle label={t("openOnDownload")} checked={files().openOnDownload} disabled={!props.store.snap()!.features.downloads} onChange={(openOnDownload) => set({ openOnDownload })} />
        </Row>
        <Row label={t("folders")} description={t("foldersHint")} info={t("foldersInfo")}>
          <Button onClick={() => void add()}>{t("addFolder")}</Button>
        </Row>
        <For each={files().folders}>
          {(path) => (
            <Row label={name(path)} description={path}>
              <Button kind="plain" label={t("removeFolderNamed", { name: name(path) })} onClick={() => keepingFocus(() => set({ folders: files().folders.filter((f) => f !== path) }))}>
                {t("removeFolder")}
              </Button>
            </Row>
          )}
        </For>
        <Show when={problem()}>
          <div class="banner" data-kind="error" role="alert">
            {problem()}
          </div>
        </Show>
      </Group>
    </Page>
  );
}
