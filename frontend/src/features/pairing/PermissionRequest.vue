<script setup lang="ts">
import { computed, ref } from 'vue';
import { Button, Switch } from '@remakelive/ui';
import { capabilityNames } from '../../lib/capability-labels';
import { request, ApiError } from '../../lib/api/client';
import type { Capability, PermissionPending, ConnectionProgress } from '../../lib/contracts';
import type { Translator } from '../../lib/translations';
import { useApproval } from './approval';
import type { Permissions } from './remote';

const props = defineProps<{ view: Permissions; t: Translator }>();
const available: Capability[] = [
  'input',
  'audio',
  'window',
  'power',
  'script',
  'network',
  'plugin',
];
const missing = computed(() => available.filter((cap) => !props.view.capabilities.includes(cap)));
const selected = ref(new Set<Capability>());
const requested = computed(() => missing.value.filter((cap) => selected.value.has(cap)));
const working = ref(false);
const message = ref('');
const { pending, start, stop, signal } = useApproval(
  (challenge: PermissionPending, signal) =>
    request<ConnectionProgress>(
      `device/self/permissions/${encodeURIComponent(challenge.id)}`,
      'ConnectionProgress',
      { signal },
    ),
  (result) => {
    if (result?.state === 'approved') {
      message.value = 'connections.permissionApprovedRetry';
      selected.value.clear();
      props.view.authorizationChanged();
    } else
      message.value = result?.state === 'rejected' ? 'pairing.pairRejected' : 'pairing.pairExpired';
  },
  (error) => {
    if (error instanceof ApiError && error.status === 401) {
      stop();
      message.value = 'connections.connectionExpired';
      props.view.authorizationChanged();
    }
  },
);
function select(cap: Capability, checked: boolean) {
  if (checked) selected.value.add(cap);
  else selected.value.delete(cap);
}
async function ask() {
  if (working.value || pending.value || !requested.value.length) return;
  working.value = true;
  try {
    const challenge = await request<PermissionPending>(
      'device/self/permissions',
      'PermissionPending',
      {
        method: 'POST',
        body: JSON.stringify({ capabilities: requested.value }),
        signal: AbortSignal.any([signal, AbortSignal.timeout(35000)]),
      },
    );
    message.value = '';
    start(challenge);
  } catch (error) {
    if (!signal.aborted) throw error;
  } finally {
    working.value = false;
  }
}
</script>

<template>
  <details v-if="missing.length" data-guide="permission-request">
    <summary>{{ t('connections.requestPermission') }}</summary>
    <p>{{ t('connections.permissionRequestHelp') }}</p>
    <Switch
      v-for="cap in missing"
      :key="cap"
      :model-value="selected.has(cap)"
      :disabled="working || !!pending"
      @update:model-value="select(cap, $event)"
    >
      {{ t.message(capabilityNames[cap] ?? cap) }}
    </Switch>
    <Button
      class="w-full"
      :disabled="working || !!pending || !requested.length"
      @click="view.attempt(ask)"
    >
      {{ t('connections.requestPermission') }}
    </Button>
    <p v-if="pending" role="status">{{ t('connections.permissionRequested') }}</p>
    <p v-else-if="message" role="status">{{ t.message(message) }}</p>
  </details>
</template>
