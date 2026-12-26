<script lang="ts">
  import type { Pairing, Permissions } from './remote';
  import { common } from '../../lib/i18n';
  import { createTranslator } from '../../lib/translations';
  let {
    view,
    translations,
  }: { view: Pairing | Permissions; translations: Record<string, string> } = $props();
  const translate = (dictionary: Record<string, string>) => createTranslator(() => dictionary);
  const t = $derived(translate(translations));
  const remote = import('./remote');
</script>

{#await remote}
  <p role="status">{t('deck.loadingWebdeck')}</p>
{:then { mountAccess }}
  <div class="remote-access" use:mountAccess={{ view, t }}></div>
{:catch}
  <p role="alert">{t(common.loadingFailedHelp)}</p>
{/await}
