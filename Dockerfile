# syntax=docker/dockerfile:1

# The Next.js UI. All data lives behind the Rust API (server/Dockerfile), so
# this image has no native modules and never opens the database.

# ──────────────────────────────────────────
# Stage 1: deps — install all dependencies
# ──────────────────────────────────────────
FROM node:22-alpine AS deps
WORKDIR /app

# Enable pnpm via corepack
RUN corepack enable && corepack prepare pnpm@10.17.1 --activate

# Copy manifests only (cache-friendly layer)
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./

# --config.minimum-release-age=0 disables the "too new" safety check that
# fires in CI when packages in the lockfile were published within the last 24h.
RUN pnpm install --frozen-lockfile --config.minimum-release-age=0


# ──────────────────────────────────────────
# Stage 2: build — compile the Next.js app
# ──────────────────────────────────────────
FROM node:22-alpine AS builder
WORKDIR /app

RUN corepack enable && corepack prepare pnpm@10.17.1 --activate

# Bring in node_modules from deps stage
COPY --from=deps /app/node_modules ./node_modules

# Copy full source
COPY . .

ENV NEXT_TELEMETRY_DISABLED=1

# SESSION_SECRET is checked at module-init time; supply a dummy 32-char value
# so `next build` can collect page data without throwing. The real secret is
# injected at runtime via the container's SESSION_SECRET env var.
ENV SESSION_SECRET=build-time-placeholder-not-used-in-prod

# next.config.ts bakes the API address into its rewrites at build time
ARG CLAYDATE_API_URL=http://claydate-api:3001
ENV CLAYDATE_API_URL=$CLAYDATE_API_URL

RUN pnpm build


# ──────────────────────────────────────────
# Stage 3: runner — minimal production image
# ──────────────────────────────────────────
FROM node:22-alpine AS runner
WORKDIR /app

ENV NODE_ENV=production
ENV NEXT_TELEMETRY_DISABLED=1
ARG CLAYDATE_API_URL=http://claydate-api:3001
ENV CLAYDATE_API_URL=$CLAYDATE_API_URL

# Create a non-root user for security
RUN addgroup --system --gid 1001 nodejs \
 && adduser  --system --uid 1001 nextjs

# Copy standalone server output
COPY --from=builder --chown=nextjs:nodejs /app/.next/standalone ./

# Copy static assets into the standalone tree where Next.js expects them
COPY --from=builder --chown=nextjs:nodejs /app/.next/static ./.next/static
COPY --from=builder --chown=nextjs:nodejs /app/public ./public

EXPOSE 3000

USER nextjs

CMD ["node", "server.js"]
