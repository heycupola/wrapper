/**
 * A static export: `next build` writes plain files to `out/` and nothing runs
 * on the server. Response headers live with the host (`vercel.json`), because
 * `headers()` here does not apply to an export.
 *
 * @type {import('next').NextConfig}
 */
const nextConfig = {
  output: "export",
  reactStrictMode: true,
  images: { unoptimized: true },
};

export default nextConfig;
