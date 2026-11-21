FROM mcr.microsoft.com/playwright:v1.56.0-noble
WORKDIR /app
ENV NODE_ENV=production
# Android packaging (Google Play): JDK 17 + Android SDK for bubblewrap's Gradle build.
ENV JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64 ANDROID_HOME=/opt/android-sdk
RUN apt-get update && apt-get install -y --no-install-recommends openjdk-17-jdk-headless unzip curl && rm -rf /var/lib/apt/lists/* \
 && mkdir -p $ANDROID_HOME/cmdline-tools && cd /tmp \
 && curl -fsSL -o tools.zip https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip \
 && unzip -q tools.zip -d $ANDROID_HOME/cmdline-tools && mv $ANDROID_HOME/cmdline-tools/cmdline-tools $ANDROID_HOME/cmdline-tools/latest && rm tools.zip \
 && mkdir -p $ANDROID_HOME/tools && ln -s $ANDROID_HOME/cmdline-tools/latest/bin $ANDROID_HOME/tools/bin \
 && yes | $ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --licenses >/dev/null \
 && $ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager "platforms;android-36" "build-tools;35.0.0" "platform-tools" >/dev/null
# Godot 4 headless + Web export templates (web builds only; templates extracted from the official .tpz).
ENV GODOT_VERSION=4.3 GODOT_BIN=/usr/local/bin/godot GODOT_SILENCE_ROOT_WARNING=1
RUN apt-get update && apt-get install -y --no-install-recommends libfontconfig1 && rm -rf /var/lib/apt/lists/* \
 && cd /tmp && curl -fsSL -o g.zip https://github.com/godotengine/godot/releases/download/${GODOT_VERSION}-stable/Godot_v${GODOT_VERSION}-stable_linux.x86_64.zip \
 && unzip -q g.zip && mv Godot_v${GODOT_VERSION}-stable_linux.x86_64 $GODOT_BIN && chmod +x $GODOT_BIN && rm g.zip \
 && T=/root/.local/share/godot/export_templates/${GODOT_VERSION}.stable && mkdir -p $T \
 && curl -fsSL -o t.tpz https://github.com/godotengine/godot/releases/download/${GODOT_VERSION}-stable/Godot_v${GODOT_VERSION}-stable_export_templates.tpz \
 && unzip -ojq t.tpz templates/web_nothreads_release.zip templates/web_nothreads_debug.zip templates/version.txt -d $T && rm t.tpz \
 && $GODOT_BIN --headless --version
COPY package.json ./
RUN npm install --omit=dev --no-audit --no-fund
# Asset library (CC0 Kenney, KayKit, Poly Haven): downloaded once per image into library/assets; failures skip a pack.
COPY scripts ./scripts
COPY src/asset-ingestion.js ./src/asset-ingestion.js
RUN node scripts/fetch-assets.js
COPY library ./library
COPY src ./src
RUN node scripts/fetch-football.js
EXPOSE 8080
CMD ["node", "src/server.js"]
