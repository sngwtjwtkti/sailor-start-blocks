// Digital Asset Links statement that lets a Sailor Android app open its game full screen (Trusted Web Activity).
export type AssetLinkRow = { package_name: string; fingerprints: string[] };

export function assetLinks(row: AssetLinkRow | null | undefined) {
  if (!row || !row.fingerprints?.length) return [];
  return [{
    relation: ["delegate_permission/common.handle_all_urls"],
    target: { namespace: "android_app", package_name: row.package_name, sha256_cert_fingerprints: row.fingerprints },
  }];
}
