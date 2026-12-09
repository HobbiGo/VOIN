# 🌐 VOIN — Native Layer 1 Blockchain (Mainnet)

VOIN adalah jaringan Layer 1 yang dibangun dengan Python, berfokus pada keamanan Post-Quantum Cryptography (PQC) dan ekosistem Web4.

## 🪙 Tokenomics (Total Supply: 260.000.000 VOIN)

Alokasi resmi VOIN mengikuti pembagian yang ditampilkan pada bagian **Tokenomics** di website:

| Alokasi | Persentase | Jumlah VOIN |
|---|---:|---:|
| Public Presale | 60% | 156.000.000 |
| Liquidity | 15% | 39.000.000 |
| Ecosystem & Rewards | 15% | 39.000.000 |
| Team & Development | 10% | 26.000.000 |
| **Total** | **100%** | **260.000.000** |

Public Presale terdiri dari **10 batch**, masing-masing dengan alokasi **15.600.000 VOIN**. Rincian vesting atau jadwal pelepasan untuk kategori selain presale tidak dinyatakan di sini dan tidak boleh diasumsikan dari persentase alokasi.

## 🗓️ Jadwal Presale (Desember 2026 - Desember 2028)

Penjualan publik dibagi menjadi **10 Batch** untuk menjaga stabilitas harga dan memberikan kesempatan yang adil bagi komunitas.

*   **Total Batch:** 10
*   **Kuota Per Batch:** 15.600.000 VOIN (10% dari total alokasi presale)
*   **Durasi:** Desember 2026 hingga Desember 2028.

### Rincian Batch:
*   **Batch 1 - 10:** Masing-masing menjual 15.600.000 VOIN.
*   Jika kuota Batch 1 habis, penjualan akan otomatis beralih ke Batch 2, dan seterusnya hingga Batch 10.

## 🚀 Cara Menjalankan Node (Lokal)

1.  Clone repository ini.
2.  Install dependensi:
    ```bash
    pip install -r requirements.txt
    pip install flask flask-cors
    ```
3.  Jalankan Node:
    ```bash
    python node.py
    ```
4.  Buka `index.html` di browser untuk melihat dashboard presale.

## 🔒 Keamanan
Jaringan ini menggunakan kombinasi validasi transaksi ECDSA (seperti Ethereum) dan ML-DSA (Post-Quantum) untuk memastikan keamanan data pengguna di masa depan.


## Treasury configuration security

The Founder/Company receiving wallet is configured only through the server-side `TREASURY_ADDRESS` environment variable. Do not add the address to public website assets, client-side configuration, public API responses, README examples, or browser dashboards. Never store a private key in this variable; it must contain only the public receiving address.


## Investor wallet session and dashboard synchronization

The investor dashboard uses a server-side wallet challenge/session flow:

- Configure `VOIN_PUBLIC_DOMAIN` to the exact public dashboard hostname (hostname only, without scheme or path). This hostname is also the only browser origin allowed by credentialed API CORS.
- Configure `apiBaseUrl` in `contract_config.js` to the HTTPS API origin when the API is hosted separately. Leave it empty only when `/api` is reverse-proxied on the dashboard origin.
- Set `INVESTOR_COOKIE_SECURE=true` when served over HTTPS. For a cross-site Pages-to-API deployment, use `INVESTOR_COOKIE_SAMESITE=None`; the server rejects `None` unless Secure cookies are enabled.
- Set `VOIN_ALLOWED_PAYMENT_TOKENS` on the API server to a comma-separated allowlist of exact BSC payment-token contract addresses. An empty or missing allowlist rejects all presale payment-token events. Include the zero address only if native BNB payment is explicitly enabled and verified for the deployed contract.
- The browser requests a one-time challenge, signs the message with the connected wallet, and sends the signature to the server for verification.
- The server stores only a hash of the session token. The raw token is delivered in an HttpOnly, Secure cookie. `SameSite=None` is required when the dashboard and API use different sites; credentialed CORS is restricted to `https://VOIN_PUBLIC_DOMAIN`.
- Dashboard purchase history is read from the server-side verified transaction ledger and is scoped to the authenticated wallet. Browser storage is not an authoritative purchase record.
- `POST /api/wallet/logout` revokes the current device session. `POST /api/wallet/logout-all` revokes all active VOIN dashboard sessions for the authenticated wallet.
- `GET /api/investor/summary` returns verified ledger totals and purchase rows. Wei values are also returned as strings to preserve integer precision.

Wallet authentication is not a blockchain payment. It must never request a private key or seed phrase. A purchase must still be explicitly approved in the wallet and independently verified on BSC Mainnet before any dashboard credit is shown.

**Preview-only status:** do not enable real-money purchases until the presale contract's actual payment-token transfer and Treasury recipient are proven from on-chain logs, the ledger write path is made atomic, and the full CI plus Render Preview tests pass.
