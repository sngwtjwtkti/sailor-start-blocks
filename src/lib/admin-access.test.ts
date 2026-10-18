import { describe, expect, it } from 'vitest';
import { canAccessOwnerConsole, redactBuildLogs } from './admin-access';

describe('Sailor owner access', () => {
  it('rejects unauthenticated requests even with an owner flag', () => {
    expect(canAccessOwnerConsole(null, true)).toBe(false);
  });
  it('rejects signed-in non-owners', () => {
    expect(canAccessOwnerConsole('user-id', false)).toBe(false);
  });
  it('allows a verified owner', () => {
    expect(canAccessOwnerConsole('owner-id', true)).toBe(true);
  });
  it('removes bearer tokens and secrets from submitted logs', () => {
    expect(redactBuildLogs('Authorization: Bearer private-token password=secret-value')).toBe('Authorization: Bearer [REDACTED] password=[REDACTED]');
  });
});