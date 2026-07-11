# syntax=docker/dockerfile:1.7

# ---------- Build stage ----------
FROM node:22-alpine AS build

WORKDIR /src

# Install deps first for cache reuse
COPY package.json package-lock.json* ./
RUN npm ci --no-audit --no-fund

# Then source
COPY . .

# Vite build → /src/dist
RUN npm run build

# ---------- Runtime stage ----------
FROM nginx:1.27-alpine AS runtime

# Nginx default listens on 80. Our config proxies /api/* to the backend service.
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /src/dist /usr/share/nginx/html

EXPOSE 80

HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
    CMD wget -qO- http://localhost/ >/dev/null || exit 1

# Base image already runs nginx via its entrypoint.
