FROM mcr.microsoft.com/playwright:v1.56.0-noble
WORKDIR /app
ENV NODE_ENV=production
COPY package.json ./
RUN npm install --omit=dev --no-audit --no-fund
COPY library ./library
COPY src ./src
EXPOSE 8080
CMD ["node", "src/server.js"]
