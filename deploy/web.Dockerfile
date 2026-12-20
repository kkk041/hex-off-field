FROM node:22-bookworm-slim AS build
WORKDIR /src
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
ARG VITE_ICP_NUMBER=
ENV VITE_ICP_NUMBER=${VITE_ICP_NUMBER}
RUN npm run build

FROM node:22-bookworm-slim AS music-runtime
WORKDIR /app
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --omit=dev --ignore-scripts
COPY frontend/music-api.mjs frontend/music-server.mjs ./
USER node
ENV HEX_MUSIC_HOST=0.0.0.0
CMD ["node", "music-server.mjs"]

FROM caddy:2-alpine
COPY --from=build /src/dist /srv
COPY deploy/Caddyfile /etc/caddy/Caddyfile
