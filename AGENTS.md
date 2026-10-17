<!-- LOVABLE:BEGIN -->
> [!IMPORTANT]
> This project is connected to [Lovable](https://lovable.dev). Avoid rewriting
> published git history — force pushing, or rebasing/amending/squashing commits
> that are already pushed — as it rewrites history on Lovable's side and the
> user will likely lose their project history.
>
> Commits you push to the connected branch sync back to Lovable and show up in
> the editor, so keep the branch in a working state.
<!-- LOVABLE:END -->

- The Sailor web app is a self-contained page in src/app/sailor.html, served at "/" by a GET server handler in src/routes/index.tsx — why: it ships its own styles, hash routing and Supabase client exactly as designed.
- The game engine (Chromium + Claude worker) is not hosted here; it runs as a separate worker (e.g. Railway) fed by the start-build Supabase edge function — why: it needs a full browser that edge workers can't run.
- The game engine worker lives in engine/ (own package.json, Dockerfile, railway.json) and deploys separately to Railway with Root Directory = /engine — why: it needs Chromium and long builds; keep it out of the web app build.
