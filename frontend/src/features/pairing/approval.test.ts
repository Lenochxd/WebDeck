import { effectScope } from 'vue';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useApproval } from './approval';

describe('device approval polling', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(0);
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('ignores a late approval after manual sign-in or unmount', async () => {
    const scope = effectScope();
    const finish = vi.fn();
    const check = vi.fn(async () => ({ state: 'approved' }));
    const approval = scope.run(() => useApproval(check, finish, vi.fn()))!;
    approval.start({ expires_at: 60 });
    approval.stop();
    approval.start({ expires_at: 60 });
    scope.stop();
    await vi.advanceTimersByTimeAsync(5000);
    expect(check).toHaveBeenCalledTimes(2);
    expect(finish).not.toHaveBeenCalled();
    expect(approval.pending.value).toBeNull();
    expect(approval.signal.aborted).toBe(true);
  });

  it('retries a temporary failure, waits for the host and stops on rejection', async () => {
    const scope = effectScope();
    const finish = vi.fn();
    const failed = vi.fn();
    const check = vi
      .fn()
      .mockRejectedValueOnce(new Error('Offline'))
      .mockResolvedValueOnce({ state: 'pending' })
      .mockResolvedValue({ state: 'rejected' });
    const approval = scope.run(() => useApproval(check, finish, failed))!;
    approval.start({ expires_at: 60 });
    await vi.advanceTimersByTimeAsync(10000);
    expect(failed).toHaveBeenCalledOnce();
    expect(check).toHaveBeenCalledTimes(3);
    expect(finish).toHaveBeenCalledExactlyOnceWith({ state: 'rejected' });
    expect(approval.pending.value).toBeNull();
    scope.stop();
  });

  it('expires without sending another claim', async () => {
    const scope = effectScope();
    const finish = vi.fn();
    const check = vi.fn(async () => ({ state: 'waiting' }));
    const approval = scope.run(() => useApproval(check, finish, vi.fn()))!;
    approval.start({ expires_at: 1 });
    await vi.advanceTimersByTimeAsync(4000);
    expect(check).toHaveBeenCalledOnce();
    expect(finish).toHaveBeenCalledExactlyOnceWith(null);
    scope.stop();
  });
});
