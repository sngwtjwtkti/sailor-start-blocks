// Web Push settings shared by the play page and the broadcast route.
// The public key is meant to be public; the private key lives in the VAPID_PRIVATE_KEY secret.
export const VAPID_PUBLIC_KEY =
  "BCi9R8X8BtwM3v_-deigy1EvxSKC59ju2zPo4piW8y7_q68hF716CFHafTyvanXB-3xBt8GNa0itjyHaNK_E6w8";

export const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Minimum time between two broadcasts for the same game. */
export const BROADCAST_COOLDOWN_MS = 10 * 60 * 1000;
