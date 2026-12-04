# Sailor Android app: one-time setup

The app is a thin native shell around https://sailor.build with Firebase push. All free.

1. **Firebase (free):** console.firebase.google.com → new project → add Android app, package `build.sailor.app` → download `google-services.json`.
   Project settings → Service accounts → Generate new private key.
2. **Upload key:** run `keytool -genkeypair -v -keystore upload.keystore -alias sailor -keyalg RSA -keysize 2048 -validity 10000`. Keep the file and passwords safe forever.
3. **GitHub → repo → Settings → Secrets → Actions**, add:
   - `GOOGLE_SERVICES_JSON_B64` = `base64 -w0 google-services.json`
   - `ANDROID_KEYSTORE_B64` = `base64 -w0 upload.keystore`
   - `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` (`sailor`), `ANDROID_KEY_PASSWORD`
4. **Hosting env:** `FCM_SERVICE_ACCOUNT` = the service-account JSON from step 1; plus `NOTIFY_SECRET` and `VAPID_PRIVATE_KEY`.
5. Apply `supabase/migrations/20261204130000_creator-notifications.sql`.
6. **Actions → "Android release bundle" → Run workflow**, download the `.aab`, upload it to Play Console (internal testing first).
