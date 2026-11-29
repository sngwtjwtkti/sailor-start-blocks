# Cloud runner

The judge is a plain headless command, so any cloud that runs a container or a Linux VM can run it:

    docker build -f sailor-engine/runner/Dockerfile -t sailor-judge .
    docker run --rm -v "$PWD/out:/out" sailor-judge platformer

It needs no GPU. Output: `out/platformer-verdict.json` plus recorded replays; exit code 1 means a check failed.

What is verified: the same command runs in GitHub Actions on every pull request (`.github/workflows/sailor-judge.yml`).
What is not: the Dockerfile has not been built (no Docker in the authoring sandbox), and nothing is deployed to a paid cloud.
