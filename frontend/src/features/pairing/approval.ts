import { onScopeDispose, shallowRef } from 'vue';

// Only one outstanding claim per challenge. Superseded replies must never log a
// device in after manual authentication or after the controls have closed.
export function useApproval<C extends { expires_at: number }, R extends { state: string }>(
  check: (challenge: C, signal: AbortSignal) => Promise<R>,
  finish: (result: R | null) => void,
  failed: (error: unknown) => void,
) {
  const pending = shallowRef<C | null>(null);
  const lifetime = new AbortController();
  let controller: AbortController | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function stop() {
    clearTimeout(timer);
    controller?.abort();
    pending.value = null;
  }

  onScopeDispose(() => {
    lifetime.abort();
    stop();
  });

  function start(challenge: C) {
    if (lifetime.signal.aborted) return;
    stop();
    pending.value = challenge;
    controller = new AbortController();
    const { signal } = controller;
    async function poll() {
      if (signal.aborted) return;
      if (Date.now() >= challenge.expires_at * 1000) {
        stop();
        finish(null);
        return;
      }
      try {
        const result = await check(
          challenge,
          AbortSignal.any([signal, AbortSignal.timeout(35000)]),
        );
        if (signal.aborted) return;
        if (result.state !== 'pending' && result.state !== 'waiting') {
          stop();
          finish(result);
          return;
        }
      } catch (error) {
        if (!signal.aborted) failed(error);
      }
      if (!signal.aborted) timer = setTimeout(poll, 2000);
    }
    void poll();
  }
  return { pending, start, stop, signal: lifetime.signal };
}
