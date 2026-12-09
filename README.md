# 🌐 VOIN — Native Layer 1 Blockchain (Mainnet)

VOIN adalah jaringan Layer 1 yang dibangun dengan Python, berfokus pada keamanan Post-Quantum Cryptography (PQC) dan ekosistem Web4.

## 🪙 Tokenomics (Total Supply: 260.000.000 VOIN)

*   **Public Presale (60%):** 156.000.000 VOIN
*   **Tim & Developer (20%):** 52.000.000 VOIN
*   **Marketing & Ekosistem (10%):** 26.000.000 VOIN
*   **Likuiditas (10%):** 26.000.000 VOIN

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
