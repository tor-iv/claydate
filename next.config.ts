import type { NextConfig } from "next";

// The Rust API (server/) owns the database, uploads and calendar feeds. In
// production Caddy routes these paths straight to it; these rewrites make the
// same URLs work in dev and anywhere the Next server is hit directly.
const API_URL = (process.env.CLAYDATE_API_URL ?? "http://127.0.0.1:3001").replace(/\/$/, "");

const nextConfig: NextConfig = {
  output: "standalone",
  images: {
    unoptimized: true,
  },
  async rewrites() {
    return [
      { source: "/api/upload", destination: `${API_URL}/api/upload` },
      { source: "/api/feed/:token", destination: `${API_URL}/api/feed/:token` },
      { source: "/api/meetup-ics/:id", destination: `${API_URL}/api/meetup-ics/:id` },
      { source: "/uploads/:filename", destination: `${API_URL}/uploads/:filename` },
    ];
  },
};

export default nextConfig;
