<script lang="ts">
  import { provideTranslations, common } from './lib/i18n';

  import { onMount, tick } from 'svelte';
  import type Learn from './features/learn/Learn.svelte';
  import { GuideWorkspace, tutorialImages } from './features/learn/workspace.svelte';
  import { tutorialActive } from './features/learn/tour-state';
  import { provideGuideHelp } from './features/learn/context';
  import type { GuideId } from './features/learn/guides';
  import type { Button, Layout } from './lib/contracts';
  import { ApiError, setToken } from './lib/api/client';
  import { Session } from './lib/session.svelte';
  import { ButtonDraft } from './features/editor/button-draft.svelte';
  import Modal from './components/Modal.svelte';
  import DeckView from './features/deck/DeckView.svelte';
  import RemoteAccess from './features/pairing/RemoteAccess.svelte';
  import { ConnectionController } from './lib/connection.svelte';
  import { onDeviceEvent } from './lib/api/realtime';
  import PairingApprovals from './features/pairing/PairingApprovals.svelte';
  import Feedback from './components/Feedback.svelte';
  import DeckControls from './features/deck/DeckControls.svelte';
  import EditorToolbar from './features/editor/EditorToolbar.svelte';
  import { UsageMonitor } from './features/deck/usage.svelte';
  import { Navigation } from './lib/navigation.svelte';
  import { DeckInteractions } from './features/deck/interactions.svelte';
  import { Execution, permissionReason } from './features/deck/execution.svelte';
  import { appearanceOf } from './features/editor/appearance';
  const connection = new ConnectionController();
  let connectionRequest = $state(0);
  let LearningView = $state<typeof Learn>();
  let learning: { open: (id?: GuideId, origin?: HTMLElement | null) => void } | undefined =
    $state();
  async function openLearning(id?: GuideId) {
    const origin = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    interactions.controls = false;
    interactions.help = false;
    LearningView ??= (await import('./features/learn/Learn.svelte')).default;
    await tick();
    learning?.open(id, origin);
  }
  onMount(() => {
    connection.start();
    const remove = onDeviceEvent((event) => {
      if (event === 'device.permissions_changed' && !session.deck?.can_edit) void session.load();
    });
    return () => {
      remove();
      connection.dispose();
    };
  });
  let error = $state(''),
    notice = $state(''),
    editing = $state(false),
    discarding = $state(false),
    settingsTab = $state('appearance'),
    transport = $state<'http' | 'socket'>('http');
  const session = new Session({
    error: (message) => (error = message),
    notice: (message) => (notice = message),
  });
  const t = provideTranslations(() => session.translations);
  const lessons: GuideWorkspace = new GuideWorkspace({
    get: () => ({ folder: navigation.active, panel: navigation.panel, editing, settingsTab }),
    set: (state) => {
      navigation.active = state.folder;
      navigation.panel = state.panel;
      editing = state.editing;
      settingsTab = state.settingsTab;
    },
    layout: () => session.layout,
    controls: (mode) => {
      interactions.controls = mode === 'controls';
      interactions.help = mode === 'shortcuts';
    },
    translate: t,
  });
  const layout: Layout | undefined = $derived(lessons.layout ?? session.layout);
  const current = $derived(
    layout?.folders.find((folder) => folder.id === navigation.active) ?? layout?.folders[0],
  );
  const draft = new ButtonDraft(
    () => session.editor,
    () => current,
    t,
  );
  const execution = new Execution();
  provideGuideHelp((id) => void openLearning(id));
  $effect(() => {
    document.documentElement.lang = t('meta.langCode');
  });
  $effect(() => {
    if (!session.deck || session.deck.can_edit) return;
    const capabilities = ['revoked', 'authorization_expired'].includes(connection.state)
      ? []
      : connection.device?.capabilities;
    if (capabilities && capabilities.join(',') !== session.deck.capabilities.join(','))
      session.deck.capabilities = [...capabilities];
  });
  const navigation: Navigation = new Navigation(
    () => layout,
    () => !!session.editor,
    {
      section: (section) => (settingsTab = section),
      tutorials: () => void openLearning(),
    },
  );
  const interactions = new DeckInteractions({
    enabled: () => !!session.deck && navigation.panel === 'deck',
    hasDialog: () =>
      $tutorialActive ||
      !!draft.button ||
      !!document.querySelector(
        '.settings-shell dialog[open], [data-learning-dialog], .driver-popover',
      ),
    closeEditor: () => {
      closeButtonEditor();
      if (!draft.button && navigation.panel === 'settings') navigation.navigate(navigation.active);
    },
    toggleEdit: () => {
      void attempt(toggleEdit);
    },
    settings: () => openSettings(),
    back: () => navigation.back(),
  });
  const appearance = $derived(appearanceOf(layout));
  const monitor = new UsageMonitor(
    () => current?.buttons ?? [],
    () => navigation.panel === 'deck',
  );
  function navigate(folder: string, replace = false) {
    navigation.navigate(folder, replace);
    interactions.controls = false;
  }
  function openSettings() {
    navigation.settings();
    interactions.controls = false;
  }
  function closeButtonEditor() {
    if (draft.dirty) discarding = true;
    else draft.button = null;
  }
  async function toggleEdit() {
    if ($tutorialActive) return;
    if (!session.editor) return;
    if (editing && (session.editor.dirty || session.editor.saving)) {
      await persist();
      if (session.editor.dirty)
        throw new Error('editor.changesWereAddedDuringSavingSaveAgainBeforeLeavingEditMode');
    }
    interactions.controls = false;
    navigation.panel = 'deck';
    editing = !editing;
  }
  async function attempt(work: () => Promise<void>) {
    error = '';
    try {
      await work();
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) session.pairing = true;
      if (e instanceof ApiError && e.status === 409 && session.editor)
        session.editor.conflict = true;
      error = e instanceof Error ? e.message : String(e);
    }
  }
  async function load() {
    error = '';
    if (await session.load()) navigation.route();
  }
  async function assets() {
    await session.assets();
  }
  async function invoke(b: Button) {
    if ($tutorialActive) return;
    if (interactions.controls) return;
    if (editing) {
      if (b.action.type === 'folder') {
        navigate(b.action.folder_id);
        return;
      }
      if (b.action.type === 'back') {
        navigation.back();
        return;
      }
      draft.open(b);
      return;
    }
    if (execution.running[b.id]) return;
    const a = b.action;
    if (a.type === 'folder') {
      navigate(a.folder_id);
      return;
    }
    if (a.type === 'reload') {
      await load();
      return;
    }
    if (a.type === 'fullscreen') {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
      return;
    }
    if (a.type === 'settings') {
      openSettings();
      return;
    }
    if (a.type === 'back') {
      navigation.back();
      return;
    }
    if (a.type === 'edit') {
      await toggleEdit();
      return;
    }
    if (a.type === 'none') return;
    if (a.type === 'usage' || a.type === 'metric') {
      await monitor.refresh();
      return;
    }
    await execution.run(b, transport);
  }
  function newFolder() {
    if (session.editor && current) navigate(session.editor.createFolder(current.id).id);
  }
  function removeFolder() {
    if (!session.editor || !current || current.id === navigation.root || current.id === 'home')
      return;
    void attempt(async () => {
      session.editor!.removeFolder(current!.id);
      navigate(session.editor!.draft.layout.folders[0]!.id, true);
    });
  }
  async function persist() {
    if ($tutorialActive) throw new Error(t('guides.library.readonly'));
    if (!session.editor) return;
    notice = '';
    await session.editor.persist();
    notice = t(common.saved);
    await session.refreshAfterSave();
  }
  onMount(() => {
    void load();
    return () => {
      session.dispose();
      interactions.dispose();
      execution.dispose();
    };
  });
</script>

<svelte:window
  onbeforeunload={(event) => {
    if (session.editor?.dirty || draft.dirty) {
      event.preventDefault();
      event.returnValue = '';
    }
  }}
  onkeydown={interactions.keyboard}
  onpopstate={() => navigation.route()}
  onhashchange={() => navigation.route()}
  oncontextmenu={interactions.context}
  onpointerdown={interactions.startHold}
  onpointerup={interactions.stopHold}
  onpointermove={interactions.moveHold}
  onpointercancel={interactions.stopHold}
/>

<svelte:head
  ><title>{t('deck.webdeckV2')}</title>{#each session.themeUrls as href}<link
      rel="stylesheet"
      {href}
    />{/each}</svelte:head
>
<div
  class="application"
  style:--feedback-bottom={`${navigation.panel === 'deck' && editing ? 180 : 12}px`}
  style:--feedback-mobile-bottom={`${navigation.panel === 'deck' && editing ? 120 : 12}px`}
  style:background-image={session.backgroundUrls[0]
    ? `url("${session.backgroundUrls[0]}")`
    : undefined}
>
  <Feedback bind:error bind:notice />
  {#if session.pairing}<RemoteAccess
      translations={session.translations}
      view={{
        screen: 'pairing',
        tutorial: $tutorialActive,
        guidePart: lessons.frame?.surface === 'pairing' ? lessons.frame.detail : undefined,
        help: () => void openLearning('pairing'),
        connect: async (token, remember) => {
          setToken(token, remember);
          await attempt(load);
          return !session.pairing && !!session.deck;
        },
      }}
    />
  {:else if session.loading}<main aria-busy="true"><p>{t('deck.loadingWebdeck')}</p></main>
  {:else if session.deck}
    <main class:deck-main={navigation.panel === 'deck'} class:editing>
      {#if ['reconnecting', 'offline'].includes(connection.state)}<p role="status">
          {t('connections.connectionReconnecting')}
        </p>{/if}
      {#if ['authorization_expired', 'revoked'].includes(connection.state)}<p role="alert">
          {t('connections.connectionExpired')}
        </p>
        <button
          onclick={() => {
            setToken('');
            connection.state = 'pairing';
            session.pairing = true;
          }}>{t('pairing.requestAccess')}</button
        >{/if}
      {#if navigation.panel === 'deck'}
        <h1 class="sr-only">{current?.label ?? t('deck.controlDeck')}</h1>
        {#if editing && current && session.editor}<EditorToolbar
            {editing}
            editor={session.editor}
            {current}
            rootId={navigation.root}
            add={newFolder}
            settings={openSettings}
            remove={removeFolder}
            save={() => {
              void attempt(persist);
            }}
            done={() => {
              void attempt(toggleEdit);
            }}
          />{/if}
        {#if layout}<DeckView
            {layout}
            folderId={current?.id ?? ''}
            buttons={current?.buttons ?? []}
            {appearance}
            {editing}
            running={execution.running}
            outcomes={execution.states}
            outcomeMessages={execution.messages}
            assetUrls={session.assetUrls}
            usage={monitor.value}
            now={monitor.now}
            usageStatus={monitor.status}
            canRun={(b) => !permissionReason(b, session.deck, editing, t)}
            reason={(b) => permissionReason(b, session.deck, editing, t)}
            invoke={(b) => {
              void attempt(() => invoke(b));
            }}
            edit={(button) => draft.open(button)}
            remove={(button) => session.editor?.removeButton(button.id)}
            add={(cell) => draft.create(cell)}
          />{/if}
      {:else if navigation.panel === 'settings' && session.editor}
        {#await import('./features/settings/SettingsView.svelte')}
          <p role="status">{t('deck.loadingWebdeck')}</p>
        {:then { default: SettingsView }}
          <SettingsView
            guidePart={lessons.frame?.surface === 'settings' ? lessons.frame.detail : undefined}
            bind:activeTab={settingsTab}
            assetUrls={session.assetUrls}
            learn={() => void openLearning()}
            {connectionRequest}
            editor={session.editor}
            catalog={session.catalog}
            languages={session.languages}
            bind:transport
            {assets}
            {attempt}
            {persist}
            back={() => navigate(navigation.active)}
            reload={() => attempt(load)}
            notify={(message) => (notice = message)}
          />
        {:catch}
          <p role="alert">{t(common.loadingFailedHelp)}</p>
        {/await}
      {/if}
    </main>
  {:else}
    <main>
      <section role="status">
        <h1>{t(common.loadingFailed)}</h1>
        <p>{t(common.loadingFailedHelp)}</p>
        <button
          onclick={() => {
            void load();
          }}>{t(common.reload)}</button
        >
      </section>
    </main>
  {/if}
</div>
<DeckControls
  {interactions}
  canEdit={!!session.editor}
  learn={() => void openLearning()}
  edit={() => void attempt(toggleEdit)}
  connect={() => {
    settingsTab = 'devices';
    connectionRequest++;
    openSettings();
  }}
  back={() => navigation.back()}
  home={() => navigate(navigation.root)}
  settings={openSettings}
  reload={() => {
    void attempt(load);
  }}
>
  {#if session.deck && !session.deck.can_edit}<RemoteAccess
      translations={session.translations}
      view={{
        screen: 'permissions',
        capabilities: [...session.deck.capabilities],
        attempt,
        authorizationChanged: () => void connection.refresh(),
      }}
    />{/if}
</DeckControls>
{#if LearningView}<LearningView
    bind:this={learning}
    canEdit={!!session.editor}
    pairing={session.pairing}
    hasFolders={!!current?.buttons.some((button) => button.action.type === 'folder')}
    prepare={(step, signal) => lessons.prepare(step, signal)}
    restore={() => lessons.restore()}
    focus={() => {
      const selector = draft.button
        ? 'dialog.editor .guide-button'
        : session.pairing
          ? '.pairing .guide-button'
          : navigation.panel === 'settings'
            ? '.settings-help'
            : '.deck-scroll';
      document.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true });
    }}
  />{/if}
{#if lessons.button && layout}{#key lessons.frame?.flavor}{#await import('./features/editor/ButtonEditorDialog.svelte')}
      <p role="status">{t('deck.loadingWebdeck')}</p>
    {:then { default: ButtonEditorDialog }}
      <ButtonEditorDialog
        bind:button={lessons.button}
        bind:activeTab={lessons.tab}
        tutorial={{
          step: lessons.step,
          detail: lessons.frame?.detail,
          audio: lessons.audio,
          images: tutorialImages,
        }}
        {layout}
        catalog={session.catalog}
        assetUrls={{ ...session.assetUrls, ...tutorialImages }}
        refreshAssets={async () => {}}
        moveButton={() => {}}
        removeButton={() => {}}
        duplicateButton={() => {}}
        commitButton={() => {}}
        {attempt}
        close={() => {}}
      />
    {:catch}
      <p role="alert">{t(common.loadingFailedHelp)}</p>
    {/await}{/key}{/if}
{#if draft.button && layout}
  {#await import('./features/editor/ButtonEditorDialog.svelte')}
    <p role="status">{t('deck.loadingWebdeck')}</p>
  {:then { default: ButtonEditorDialog }}
    <ButtonEditorDialog
      bind:button={draft.button}
      suspended={$tutorialActive}
      {layout}
      catalog={session.catalog}
      assetUrls={session.assetUrls}
      refreshAssets={(id) => session.refreshAsset(id)}
      moveButton={(delta) => draft.move(delta)}
      protectedSettings={session.editor?.isSettingsButton(draft.button.id) ?? false}
      removeButton={() => draft.remove()}
      duplicateButton={() => {
        draft.duplicate();
        void attempt(assets);
      }}
      commitButton={() => {
        draft.commit();
        void attempt(assets);
      }}
      {attempt}
      close={closeButtonEditor}
    />
  {:catch}
    <p role="alert">{t(common.loadingFailedHelp)}</p>
  {/await}
{/if}

{#if discarding}
  <Modal label={t('editor.unsavedButtonChanges')} close={() => (discarding = false)}>
    <h2>{t('editor.unsavedButtonChanges')}</h2>
    <p>{t('editor.discardButtonHelp')}</p>
    <button class="primary" onclick={() => (discarding = false)}>{t('editor.keepEditing')}</button>
    <button
      class="danger"
      onclick={() => {
        discarding = false;
        draft.button = null;
      }}>{t('editor.discardChanges')}</button
    >
  </Modal>
{/if}

{#if session.deck?.can_edit}<PairingApprovals
    tutorial={lessons.frame?.detail === 'approval'}
    capabilities={session.deck.capabilities}
    suggested={Object.values(session.deck.button_capabilities)}
    {attempt}
  />{/if}
