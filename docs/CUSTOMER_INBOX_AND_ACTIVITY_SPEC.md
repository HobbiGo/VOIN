# VOIN Customer Inbox and Account Activity — Design Specification

**Status:** design/prototype only. No live customer data, authentication integration, wallet connection, payment, blockchain verification, or token allocation is implemented here.

## Customer experience

The signed-in account area is intended to provide two distinct views:

1. **Inbox & Updates** — official project announcements, development updates, security notices, account notices, and important policy changes.
2. **Purchase History / Allocation Record** — a private per-account record of transactions after a separately reviewed system has verified the relevant settlement evidence.

The static `inbox.html` file is only a UI preview. It contains sample messages and local read/unread interactions. It must not be represented as a live customer inbox.

## Proposed navigation

- Dashboard overview
- Purchase history
- VOIN allocation summary
- Claim / distribution status (only after the project rules and contracts are independently verified)
- Inbox & Updates
- Account security

## Purchase-history record fields (future design)

Each record should be scoped to an authenticated internal account ID, not merely to a wallet address. Suggested fields:

- internal immutable record ID;
- account ID;
- source asset and source network;
- destination network (BSC in the current design);
- transaction reference / hash and explorer reference;
- received asset amount and asset decimals;
- quote timestamp, quote expiry, price source identifier, and quoted USD value;
- fee components shown separately;
- batch number and batch price used for the calculation;
- settlement status and verification timestamp;
- final reconciled VOIN entitlement, if and only if the authoritative ledger confirms it;
- correction / refund / reversal references, if applicable;
- audit timestamps and event history.

Do not store seed phrases, private keys, wallet recovery codes, or unnecessary personal data. Avoid copying secrets or full authentication tokens into logs.

## Status model — do not collapse these states

- `QUOTE_ONLY`: estimate only; no payment is claimed.
- `SUBMITTED_UNVERIFIED`: a reference was submitted, but no settlement has been confirmed.
- `SOURCE_CONFIRMED`: source-chain evidence has been checked to the required confirmation policy.
- `DESTINATION_SETTLED`: the separately reviewed cross-chain process has proven destination-side settlement.
- `LEDGER_RECORDED`: an authoritative server-side ledger has recorded the reconciled entitlement.
- `REVERSED_OR_REFUNDED`: a correction/reversal was recorded with its own audit trail.

A frontend must never promote a record to a later state based only on localStorage, a browser event, a user-provided wallet address, or a client-side success message.

## Inbox message model

Suggested server-side fields:
- message ID;
- recipient account ID, or an explicit broadcast audience;
- category: `ANNOUNCEMENT`, `ACCOUNT`, `SECURITY`, `SYSTEM`;
- title and body;
- created-at timestamp and publisher identity;
- publication status and optional expiry;
- read-at timestamp per recipient;
- immutable revision / audit record.

Project-wide notices should be authored by authorized staff and visibly identify the publisher and publication date. Account-specific messages must be access-controlled so one customer cannot read another customer's messages.

## Digital-signature and security boundaries

Digital signatures can authenticate a message or prove that a key approved a specific payload. They do not, by themselves, prove that a payment settled, that a wallet belongs to a particular legal person, or that a VOIN balance is correct.

For any future reviewed implementation:
- verify signatures on the server against a canonical, domain-separated payload;
- include chain/network, account, purpose, nonce, expiry, and payload hash to prevent replay and cross-context reuse;
- never request or store private keys or seed phrases;
- separate message-signing keys from admin publishing credentials and transaction-verification services;
- enforce server-side authorization and account ownership on every read/write;
- keep append-only audit events for status changes and corrections;
- protect sessions with secure cookie settings, CSRF defenses where applicable, rate limits, and session revocation;
- do not expose admin signing keys to browser code;
- use independent security review before connecting any real financial system.

The existing project's signature/security work must be reviewed against these requirements; this document does not certify that it already meets them.

## Presale lifecycle consistency

If a future authoritative purchase ledger is ever approved, the final entitlement shown in the account must follow the project's separately approved Presale close → reconciliation → finalization → distribution-start lifecycle. The final reconciled entitlement is then split into the agreed 40% / 30% / 30% Terms. The inbox can notify a customer of a state change, but must not create or change their entitlement.

## Current prototype scope

- `inbox.html`: static inbox visual preview with sample announcements and local read/unread toggles.
- No login integration, database, wallet provider, blockchain RPC, bridge, payment gateway, live customer record, or signature verification.
- Existing `index.html` and `dashboard.html` are intentionally untouched to preserve the current site design and behavior.
- No changes to `main` or production deployment.


## Customer Account Center UI preview

- `customer-account-center.html` menyatukan Overview, Inbox & Updates, Purchase History, Allocation & Claim Status, dan Account Security.
- Semua isi yang ditampilkan merupakan placeholder/sample. Tidak ada saldo, pembelian, entitlement, atau klaim nyata.
- Navigasi ke `dashboard.html` hanya berupa tautan; file dashboard dan implementasi Wallet Connection tidak diubah.
- Inbox memakai data contoh di memori halaman untuk demo filter dan read/unread. Perubahan tersebut tidak disimpan ke akun atau server.
- Purchase History tidak mengarang transaksi. Allocation menampilkan proporsi rancangan 40% / 30% / 30% tanpa menghitung jumlah token karena entitlement final belum direkonsiliasi.
- Halaman belum terhubung ke autentikasi, database, backend, wallet provider, pembayaran, bridge, RPC, atau signature verification.
- Integrasi berikutnya harus menggunakan autentikasi server-side dan ledger otoritatif per akun; browser/localStorage tidak boleh menjadi sumber kebenaran status transaksi atau alokasi.
