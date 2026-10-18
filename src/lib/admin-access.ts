export function canAccessOwnerConsole(verifiedUserId: string | null, hasOwnerRole: boolean): boolean {
  return Boolean(verifiedUserId) && hasOwnerRole === true;
}

export function redactBuildLogs(logs: string): string {
  return logs
    .replace(/Bearer\s+\S+/gi, 'Bearer [REDACTED]')
    .replace(/\b(?:sk-[\w-]+|sb_secret_[\w-]+|eyJ[\w-]+\.[\w-]+\.[\w-]+)\b/g, '[REDACTED]')
    .replace(/((?:api[_-]?key|password|secret|access_token|refresh_token)\s*["']?\s*[:=]\s*["']?)[^\s,"'}]+/gi, '$1[REDACTED]');
}