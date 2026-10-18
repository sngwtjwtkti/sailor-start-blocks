// Web Push settings shared by the play page and the broadcast route.
// The public key is meant to be public; the private key lives in the VAPID_PRIVATE_KEY secret.
export const VAPID_PUBLIC_KEY =
  "BF0rI8O48lNAtXy0bewlMVPLZ6aCm4E5PI_VoEu8P3CMQv7bAlNL0yI-7azGjJc0punVNNjl7WtnLlbJC4aY7SQ";

export const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Minimum time between two broadcasts for the same game. */
export const BROADCAST_COOLDOWN_MS = 10 * 60 * 1000;
