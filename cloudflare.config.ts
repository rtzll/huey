import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "huey",
    compatibilityDate: "2026-12-16",
    domains: ["huey.christianrotzoll.com"],
    workersDev: false,
    previewUrls: false,
  },
});
