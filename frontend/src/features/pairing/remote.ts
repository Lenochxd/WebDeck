import { createApp, h, shallowRef } from 'vue';
import type { Capability } from '../../lib/contracts';
import type { Translator } from '../../lib/translations';
import PairingView from './PairingView.vue';
import PermissionRequest from './PermissionRequest.vue';

export type Pairing = {
  screen: 'pairing';
  tutorial: boolean;
  guidePart: string | undefined;
  help: () => void;
  connect: (token: string, remember: boolean) => Promise<boolean>;
};
export type Permissions = {
  screen: 'permissions';
  capabilities: Capability[];
  attempt: (work: () => Promise<void>) => Promise<void>;
  authorizationChanged: () => void;
};

type AccessProps = { view: Pairing | Permissions; t: Translator };

// Keep form state and in-flight requests when the host updates permissions or locale.
export function mountAccess(node: HTMLElement, initial: AccessProps) {
  const props = shallowRef(initial);
  const app = createApp(() => {
    const { view, t } = props.value;
    return view.screen === 'pairing'
      ? h(PairingView, { view, t })
      : h(PermissionRequest, { view, t });
  });
  app.mount(node);
  return {
    update(next: AccessProps) {
      props.value = next;
    },
    destroy() {
      app.unmount();
    },
  };
}
