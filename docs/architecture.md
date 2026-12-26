# Architecture

The Rust library exposes feature modules directly from `src/lib.rs`.

| Responsibility | Module |
| --- | --- |
| Generated contracts | `contracts.rs` |
| Schema and semantic validation | `domain.rs` |
| Atomic config transactions and confined assets | `storage.rs` |
| Device grants and hashed tokens | `sessions.rs` |
| Admission, execution and shutdown | `executor.rs` |
| JavaScript behavior and workflows | `runtime/src/`, embedded through `runtime/dist/` |
| VM owner and isolated script/plugin contexts | `runtime/` Rust module |
| Authorized native primitives | `capabilities/` input, processes, metrics, HTTP/WebSocket, audio, system, capture, scoped secrets/storage and trusted process host |
| HTTP and Socket.IO | `server.rs` composition; `server/` auth, commands, configuration, devices, assets, integrations, metadata and realtime |
| Tray and QR | `desktop.rs`, `qr.rs` |
| Verified updates and rollback | `update.rs` |

Async routes share bounded blocking admission. Ordinary command effects pass through one VM owner, which serializes synchronous host calls. Authorization and network policy have four slots, disk operations have four,
and hardware queries have two. Each worker retains its permit until completion even
if its observer disconnects. HTTP and realtime use the same authorization helper;
supplied credentials are checked against current grants on every invocation and never
fall back to local administration. Saturation fails before effect admission.

The VM bridge carries Rust capability checks and a shared deadline through nested
commands. Subprocess helpers clamp their timeout to the remaining budget. Process
and audio owners define shutdown and cleanup; prepared audio stays paused until all
outputs are ready and the execution context still permits playback. Synchronous OS
calls cannot always be interrupted, so observer timeout does not prove cancellation
and clients must not automatically replay an uncertain command.

The Svelte app composes `DeckView`, `EditorToolbar`, `ButtonEditorDialog`, and
appearance/integration/device settings components. `Editor` owns draft mutations,
revision and save generations. `AssetCache` owns object URLs and bounds loading;
`UsageMonitor` owns metric polling. `ActionFields` adds searchable action selection
above the recursive `Fields` fallback. `schema.ts` owns schema interpretation;
`api/http.ts` and `api/realtime.ts` own their transport lifecycles, with `lib/api/client.ts`
providing endpoint functions. Generated contracts live in `lib/contracts.ts`.

`Modal` and the shared `modal` action use native dialogs with explicit Tab cycling
and focus restoration. WindRust compiles the shared stylesheet. Design tokens and semantic
recipes live in `frontend/src/styles/recipes.css`, while `styles/base.css` and
`features/settings/settings.css` are post-processed native-normalization inputs.
The application imports only the generated stylesheet; Vite emits `frontend/dist`. Both server and client contracts come from `contracts/v2.schema.json`.
`lib/messages.ts`, `lib/translations.ts`, and `lib/i18n.ts` separate stable UI copy,
fallback/interpolation, and per-application reactive translation context.

`Session`, `Navigation`, `DeckInteractions`, `Execution`, and `ButtonDraft` own
loading, hashes, gestures, outcomes, and staged edits respectively. `App.svelte`
composes these owners and imports settings and the button editor when opened.

The remote-device screens are Vue components compiled by Vize. `RemoteAccess.svelte`
loads `features/pairing/remote.ts` only when pairing or requesting permissions.
The adapter updates a shallow Vue ref in place so permission and language changes
preserve form state. It unmounts Vue when the screen closes. `useApproval` owns
the active claim, retry timer and abort signals. `Session` and the existing HTTP
client retain ownership of the device token and boot sequence. Host approvals
remain in `PairingApprovals.svelte`.

Remaining plan work is tracked in the
[implementation progress](improvement-progress.md).


The binaries are `webdeck`, `console`, `update`, `webdeck-qr` and the development packager `package`. `webdeckctl` is the administrative CLI; it parses arguments in `src/bin/webdeckctl.rs` and calls the shared `src/admin` module. Runtime data lives in the selected config directory. Shipped data consists of v2 defaults, translations, version metadata and application icons.

Device connections have one LAN listener owner in `connection::manager`; `network`
re-exports it for compatibility. `connection::discovery` enumerates interfaces and
`connection::permissions` derives deck permission profiles. `Sessions` remains the
shared HTTP/Socket.IO authority for persisted grants, invitation pairing, requests,
and active device presence. The Svelte connection hub consolidates networking and
device management, and `ConnectionController` coordinates read-only recovery.
See [connection APIs, security and storage compatibility](v2/CONNECTIONS.md).
