<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { Button, Switch, TextField } from '@remakelive/ui';
import { contract, request } from '../../lib/api/client';
import type { PairingChallenge, PairingResult } from '../../lib/contracts';
import type { Translator } from '../../lib/translations';
import { suggestDeviceName } from './device-name';
import { useApproval } from './approval';
import type { Pairing } from './remote';

const props = defineProps<{ view: Pairing; t: Translator }>();
const manualOpen = ref(false);
const credential = ref('');
const name = ref('');
const remember = ref(true);
const working = ref(false);
const message = ref('');
const error = ref('');
const storageKey = 'webdeck.pairing';
let invitation = '';

function report(reason: unknown) {
  error.value = reason instanceof Error ? reason.message : String(reason);
}
const { pending, start, stop, signal } = useApproval(
  async (challenge: PairingChallenge, signal) => {
    const result = await request<PairingResult>('pairing/claim', 'PairingResult', {
      method: 'POST',
      body: JSON.stringify({ id: challenge.id, secret: challenge.secret }),
      signal,
    });
    if (!signal.aborted) error.value = '';
    return result;
  },
  (result) => {
    sessionStorage.removeItem(storageKey);
    if (result?.state === 'approved') void authenticate(result.token, false);
    else
      message.value = result?.state === 'rejected' ? 'pairing.pairRejected' : 'pairing.pairExpired';
  },
  report,
);
const code = computed(() =>
  props.view.tutorial ? (props.view.guidePart === 'waiting' ? '123456' : '') : pending.value?.code,
);
const helpLabel = computed(() =>
  props.t('guides.library.contextHelp', { topic: props.t('pairing.connectYourDevice') }),
);

async function ask() {
  if (props.view.tutorial || working.value || pending.value || !name.value.trim()) return;
  working.value = true;
  error.value = message.value = '';
  try {
    const challenge = await request<PairingChallenge>('pairing/request', 'PairingChallenge', {
      method: 'POST',
      body: JSON.stringify({ name: name.value.trim(), ...(invitation ? { invitation } : {}) }),
      signal: AbortSignal.any([signal, AbortSignal.timeout(35000)]),
    });
    if (signal.aborted) return;
    invitation = '';
    sessionStorage.setItem(storageKey, JSON.stringify(challenge));
    start(challenge);
  } catch (reason) {
    if (!signal.aborted) report(reason);
  } finally {
    working.value = false;
  }
}

async function authenticate(token: string, manual: boolean) {
  if (working.value || !token.trim() || (manual && props.view.tutorial)) return;
  working.value = true;
  error.value = message.value = '';
  const previous = pending.value;
  stop();
  try {
    if (await props.view.connect(token, remember.value)) {
      credential.value = '';
      sessionStorage.removeItem(storageKey);
    } else error.value = manual ? 'pairing.pairInvalidToken' : 'pairing.pairConnectFailed';
  } catch (reason) {
    report(reason);
  } finally {
    if (previous && error.value) start(previous);
    working.value = false;
  }
}
function toggle(event: Event) {
  if (!props.view.tutorial && event.currentTarget instanceof HTMLDetailsElement)
    manualOpen.value = event.currentTarget.open;
}

onMounted(async () => {
  const fragment = new URLSearchParams(location.hash.slice(1));
  invitation = fragment.get('connect') ?? '';
  if (invitation) history.replaceState(null, '', location.pathname + location.search);
  const saved = sessionStorage.getItem(storageKey);
  if (saved) {
    try {
      const challenge = contract<PairingChallenge>('PairingChallenge', JSON.parse(saved));
      if (challenge.expires_at > Date.now() / 1000) start(challenge);
      else sessionStorage.removeItem(storageKey);
    } catch {
      sessionStorage.removeItem(storageKey);
    }
  }
  const suggestion = await suggestDeviceName(navigator, props.t('pairing.phoneNameExample'));
  if (signal.aborted) return;
  if (!name.value) name.value = suggestion;
  if (invitation && !pending.value) void ask();
});
</script>

<template>
  <main class="pairing" data-guide="pairing-screen">
    <div class="pair-icon" aria-hidden="true">↗</div>
    <div class="pairing-heading">
      <h1>{{ t('pairing.connectYourDevice') }}</h1>
      <Button
        v-if="!view.tutorial"
        class="guide-button ui-icon-button"
        :aria-label="helpLabel"
        :title="helpLabel"
        @click="view.help"
      >
        <span aria-hidden="true">?</span>
      </Button>
    </div>
    <p>{{ t('pairing.pairIntro') }}</p>
    <p v-if="error" class="pair-error" role="alert">{{ t.message(error) }}</p>
    <p v-if="message" role="status">{{ t.message(message) }}</p>
    <div data-guide="pairing-remember">
      <Switch
        v-model="remember"
        :aria-label="t('pairing.rememberDevice')"
        aria-describedby="remember-help"
      >
        {{ t('pairing.rememberDevice') }}
        <small id="remember-help" class="mt-1 block text-[var(--text-muted)]">{{
          t('pairing.rememberDeviceHelp')
        }}</small>
      </Switch>
    </div>
    <div v-if="code" class="waiting" role="status">
      <h2>{{ t('pairing.waitingHost') }}</h2>
      <p class="device-name">{{ name }}</p>
      <div class="pair-code" data-guide="pairing-code">{{ code }}</div>
      <p v-if="view.tutorial">{{ t('guides.library.example') }}</p>
      <p>{{ t('pairing.pairCompareCode') }}</p>
      <p>{{ t('pairing.pairWaitHelp') }}</p>
    </div>
    <form v-else @submit.prevent="ask">
      <label
        >{{ t('devices.deviceName') }}
        <TextField
          v-model="name"
          data-guide="pairing-name"
          :placeholder="t('pairing.phoneNameExample')"
          maxlength="128"
          autocomplete="nickname"
          required
        />
      </label>
      <Button
        type="submit"
        data-guide="pairing-request"
        class="primary"
        :disabled="working || !name.trim()"
      >
        {{ working ? t('pairing.connecting') : t('pairing.requestAccess') }}
      </Button>
    </form>
    <details
      data-guide="pairing-token"
      :open="view.tutorial ? view.guidePart === 'token' : manualOpen"
      @toggle="toggle"
    >
      <summary>{{ t('pairing.usePairingToken') }}</summary>
      <p id="manual-pair-help">{{ t('pairing.manualPairHelp') }}</p>
      <form @submit.prevent="authenticate(credential, true)">
        <label
          >{{ t('pairing.pairingToken') }}
          <TextField
            v-model="credential"
            type="password"
            aria-describedby="manual-pair-help"
            autocomplete="off"
            required
          />
        </label>
        <Button
          type="submit"
          class="primary"
          aria-describedby="manual-pair-help"
          :disabled="working || !credential.trim()"
        >
          {{ working ? t('pairing.connecting') : t('pairing.connect') }}
        </Button>
      </form>
    </details>
  </main>
</template>
