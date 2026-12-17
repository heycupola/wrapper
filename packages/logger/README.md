# `@repo/logger`

Tagged local logging for the Wrapper CLI, built on Consola. It writes to a log
file on disk and makes no network calls.

## Usage

```ts
import { initLogger, createLogger } from "@repo/logger";

await initLogger();

const log = createLogger("cli");
log.info("Starting up");
log.debug("Detailed info", { sessionId: "abc123" });
```

## Exports

| Export              | Description                                                           |
| ------------------- | --------------------------------------------------------------------- |
| `initLogger()`      | Loads config; in dev mode, truncates the log file                     |
| `createLogger(tag)` | Tagged Consola logger                                                 |
| `getConfigDir()`    | Config directory (`<config>/wrapper`, or `wrapper-dev` in dev mode)   |
| `getLogsDir()`      | Logs directory (`<state>/wrapper/logs`, or `wrapper-dev` in dev mode) |

## Behaviour matrix

| Mode                        | Console output        | File transport |
| --------------------------- | --------------------- | -------------- |
| Default (prod)              | off                   | yes            |
| `NODE_ENV=development/test` | yes (Consola colours) | yes            |
| `CI=…` (any value)          | off                   | yes            |

## Log files

| Mode | File                                 |
| ---- | ------------------------------------ |
| Dev  | `<state>/wrapper-dev/logs/debug.log` |
| Prod | `<state>/wrapper/logs/wrapper.log`   |

Override with `WRAPPER_LOG_FILE`. Files are created with mode `0600`.

Format: `[ISO timestamp] [LEVEL] [tag] message`

## Environment variables

| Variable           | Description                                         | Default                   |
| ------------------ | --------------------------------------------------- | ------------------------- |
| `WRAPPER_LOG`      | Log level (`debug`, `info`, `warn`, `error`, `off`) | Dev: `info`, Prod: `warn` |
| `WRAPPER_LOG_FILE` | Override the log file path                          | platform default          |
| `NODE_ENV`         | `development`/`test` enables isolated dev mode      | unset (production)        |
| `CI`               | Any value enables CI mode                           | unset                     |

## Dev workflow

```sh
bun run log:watch    # tail the active log file
wrapper logs -f      # same thing via the Wrapper CLI
```
