import solidPlugin from "@opentui/solid/bun-plugin";

/** Builds dist/ideactl, one file with Bun and OpenTUI inside. */
const result = await Bun.build({
  entrypoints: ["src/main.tsx"],
  plugins: [solidPlugin],
  minify: true,
  define: { "process.env.OPENTUI_LIBC": JSON.stringify("glibc") },
  compile: {
    target: "bun-linux-x64",
    outfile: "dist/ideactl",
    // By default the executable would obey the bunfig.toml and .env of any directory it is run in.
    autoloadBunfig: false,
    autoloadDotenv: false,
    autoloadTsconfig: false,
    autoloadPackageJson: false,
  },
});
if (!result.success) throw new AggregateError(result.logs, "build failed");
