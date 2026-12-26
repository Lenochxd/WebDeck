<script lang="ts">
  import GuideButton from '../learn/GuideButton.svelte';
  import type { GuideId } from '../learn/guides';
  import { useTranslations, common } from '../../lib/i18n';
  const t = useTranslations();

  import { tick } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import type { Editor } from '../editor/editor.svelte';
  import type { CatalogResponse } from '../../lib/contracts';
  import AppearanceSettings from './AppearanceSettings.svelte';
  import IntegrationSettings from './IntegrationSettings.svelte';
  import ConnectionHub from '../connections/ConnectionHub.svelte';
  import RuntimeSettings from './RuntimeSettings.svelte';
  import BackupSettings from './BackupSettings.svelte';
  let {
    guidePart,
    activeTab = $bindable('appearance'),
    connectionRequest = 0,
    editor,
    catalog = null,
    languages,
    transport = $bindable(),
    assets,
    attempt,
    persist,
    back,
    reload,
    notify,
    learn,
    assetUrls = {},
  }: {
    guidePart?: string | undefined;
    activeTab?: string;
    connectionRequest?: number;
    editor: Editor;
    catalog?: CatalogResponse | null;
    languages: string[];
    transport: 'http' | 'socket';
    assets: () => Promise<void>;
    attempt: (work: () => Promise<void>) => Promise<void>;
    persist: () => Promise<void>;
    back: () => void;
    reload: () => Promise<void>;
    notify: (message: string) => void;
    learn: () => void;
    assetUrls?: Record<string, string>;
  } = $props();
  let shell: HTMLDivElement;
  let invalid = $state(false);
  async function updateValidity() {
    await tick();
    if (!shell?.isConnected) return;
    invalid = !!shell.querySelector('input:invalid, [aria-invalid="true"]');
  }
  async function validatedPersist() {
    await updateValidity();
    if (invalid) throw new Error(t('editor.correctInvalidFields'));
    await persist();
  }
  function observeValidity(node: HTMLDivElement) {
    const events = ['input', 'change', 'click'] as const;
    for (const event of events) node.addEventListener(event, updateValidity);
    return {
      destroy() {
        for (const event of events) node.removeEventListener(event, updateValidity);
      },
    };
  }
  const helpTopics: Record<string, GuideId> = {
    appearance: 'appearance',
    integrations: 'integrations',
    devices: 'connections',
    backups: 'backups',
    runtime: 'runtime',
  };
  const sections = [
    ['appearance', 'editor.appearance', 'monitor'],
    ['integrations', 'settings.integrations', 'layers'],
    ['devices', 'connections.devicesConnections', 'devices'],
    ['backups', 'backups.backups', 'folder'],
    ['runtime', 'runtime.runtime', 'grid'],
  ] as const;

  const SHELL_CLASSES =
    'ml-auto mr-auto mb-10 mt-3 min-w-0 max-w-[1280px] max-[800px]:mb-6 max-[800px]:mt-0';
  const HEADER_CLASSES =
    'sticky top-0 z-10 grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-6 gap-y-2.5 border-0 border-b border-solid border-[var(--border-subtle)] bg-[var(--canvas)] pb-5 pt-2 max-[800px]:gap-x-3 max-[800px]:gap-y-2 max-[800px]:pb-3 max-[480px]:grid-cols-1 max-[480px]:static';
  const HEADING_CLASSES =
    'flex min-w-0 items-center gap-6 max-[800px]:flex-wrap max-[800px]:gap-x-4 max-[800px]:gap-y-1 max-[480px]:block';
  const TITLE_CLASSES =
    'm-0 [overflow-wrap:anywhere] text-[length:1.3rem] font-semibold tracking-[-0.025em] max-[800px]:text-[length:1.1rem]';
  const BACK_CLASSES =
    'flex items-center gap-2 border-0 bg-transparent px-0 py-2 text-[length:0.82rem] text-[var(--text-muted)] hover:bg-transparent hover:text-[var(--text)] max-[800px]:text-[length:0.75rem]';
  const ACTIONS_CLASSES = 'flex min-w-0 justify-end [overflow-wrap:anywhere]';
  const STATUS_CLASSES = 'col-span-full m-0 text-right text-[length:0.75rem]';
  const LAYOUT_CLASSES =
    'grid grid-cols-[210px_minmax(0,1fr)] gap-8 pt-7 max-[800px]:grid-cols-1 max-[800px]:gap-5 max-[800px]:pt-4';
  const NAV_CLASSES = 'min-w-0 max-[800px]:flex max-[800px]:flex-col max-[800px]:gap-2';
  const TABS_CLASSES =
    'flex flex-col gap-1.5 max-[800px]:flex-row max-[800px]:gap-1 max-[800px]:overflow-x-auto max-[800px]:pb-1.5';
  const TAB_CLASSES =
    'flex min-h-12 shrink-0 items-center gap-3 border border-solid border-transparent bg-transparent px-3 py-3 text-left text-[length:0.82rem] text-[var(--text-muted)] hover:bg-[var(--surface)] hover:text-[var(--text)] aria-selected:border-[var(--border-subtle)] aria-selected:bg-[var(--surface-raised)] aria-selected:text-[var(--text)] max-[800px]:min-h-11 max-[800px]:whitespace-nowrap max-[800px]:px-3 max-[800px]:py-2.5';
  const ICON_WRAP_CLASSES = 'inline-flex shrink-0 max-[800px]:hidden';
  const HELP_CLASSES =
    'mt-7 flex items-center gap-2.5 border-0 bg-transparent p-3 text-left text-[length:0.82rem] text-[var(--text-muted)] max-[800px]:m-0 max-[800px]:self-start max-[800px]:px-0 max-[800px]:py-1.5';
  const SECTIONS_CLASSES = 'min-w-0 [&>div]:min-w-0';
</script>

<div class={`settings-shell ${SHELL_CLASSES}`} bind:this={shell} use:observeValidity>
  <header class={`settings-header ${HEADER_CLASSES}`}>
    <div class={`settings-heading ${HEADING_CLASSES}`}>
      <button class={`settings-back ${BACK_CLASSES}`} onclick={back}
        ><Icon name="back" size={18} />{t('settings.backToDeck')}</button
      >
      <h1 class={TITLE_CLASSES}>{t(common.settings)}</h1>
    </div>
    <div class={ACTIONS_CLASSES}>
      <GuideButton guide={helpTopics[activeTab] ?? 'overview'} label={t(common.settings)} />
      <button
        class="primary border-[#555963] bg-[#363940] text-[var(--text)] hover:bg-[#444850]"
        data-guide="settings-save"
        aria-describedby="settings-save-status"
        disabled={!editor.dirty || editor.saving || invalid}
        onclick={() => attempt(validatedPersist)}>{t(common.save)}</button
      >
    </div>
    <p
      id="settings-save-status"
      class={STATUS_CLASSES}
      class:text-[var(--text)]={editor.dirty}
      aria-live="polite"
    >
      {editor.saving
        ? t('editor.saving')
        : editor.conflict
          ? t('editor.conflictDraftPreserved')
          : editor.failure
            ? t('editor.saveFailedDraftPreserved')
            : editor.dirty
              ? t('editor.unsavedChanges')
              : t('editor.allChangesSaved')}
    </p>
  </header>
  <div class={`settings-layout ${LAYOUT_CLASSES}`}>
    <nav class={`settings-navigation ${NAV_CLASSES}`}>
      <div
        class={`settings-tabs ${TABS_CLASSES}`}
        role="tablist"
        aria-label={t('settings.settingsSections')}
      >
        {#each sections as [id, label, icon]}<button
            role="tab"
            id={`tab-${id}`}
            aria-controls={`panel-${id}`}
            aria-selected={activeTab === id}
            tabindex={activeTab === id ? 0 : -1}
            onclick={() => (activeTab = id)}
            onkeydown={(event) => {
              const index = sections.findIndex(([key]) => key === activeTab);
              const next =
                event.key === 'ArrowRight' || event.key === 'ArrowDown'
                  ? (index + 1) % sections.length
                  : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
                    ? (index + sections.length - 1) % sections.length
                    : event.key === 'Home'
                      ? 0
                      : event.key === 'End'
                        ? sections.length - 1
                        : -1;
              if (next >= 0) {
                event.preventDefault();
                activeTab = sections[next]![0];
                document.getElementById(`tab-${activeTab}`)?.focus();
              }
            }}
            class={TAB_CLASSES}
            ><span class={ICON_WRAP_CLASSES}><Icon name={icon} size={19} /></span><span
              >{t(label)}</span
            ></button
          >{/each}
      </div>
      <button class={`settings-help ${HELP_CLASSES}`} onclick={learn}
        ><Icon name="grid" size={17} />{t('settings.settingsHelp')}</button
      >
    </nav>
    <div class={`settings-sections ${SECTIONS_CLASSES}`}>
      <div
        role="tabpanel"
        id="panel-appearance"
        aria-labelledby="tab-appearance"
        hidden={activeTab !== 'appearance'}
      >
        <AppearanceSettings {editor} {languages} {assets} {attempt} {assetUrls} />
      </div>
      <div
        role="tabpanel"
        id="panel-integrations"
        aria-labelledby="tab-integrations"
        hidden={activeTab !== 'integrations'}
      >
        <IntegrationSettings {editor} {catalog} persist={validatedPersist} {attempt} />
      </div>
      <div
        role="tabpanel"
        id="panel-runtime"
        aria-labelledby="tab-runtime"
        hidden={activeTab !== 'runtime'}
      >
        {#if activeTab === 'runtime'}
          <RuntimeSettings {attempt} {reload} />
        {/if}
      </div>
      <div
        role="tabpanel"
        id="panel-devices"
        aria-labelledby="tab-devices"
        hidden={activeTab !== 'devices'}
      >
        <ConnectionHub {guidePart} {attempt} bind:transport trigger={connectionRequest} />
      </div>
      <div
        role="tabpanel"
        id="panel-backups"
        aria-labelledby="tab-backups"
        hidden={activeTab !== 'backups'}
      >
        <BackupSettings tutorialPreview={guidePart === 'preview'} {editor} {reload} {notify} />
      </div>
    </div>
  </div>
</div>
