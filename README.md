# VOIN — Blockchain Project (Development / Testnet)

VOIN adalah proyek blockchain yang sedang dikembangkan dengan fokus pada keamanan, Post-Quantum Cryptography (PQC), dan ekosistem Web4. Repository ini memuat komponen node, dashboard, serta kode pendukung presale untuk kebutuhan pengembangan dan pengujian.

> **Status:** dokumentasi dan implementasi masih dalam tahap pengembangan. Seluruh pengujian transaksi yang dijelaskan di repository ini harus dilakukan pada jaringan **Testnet** menggunakan aset uji. Dokumen ini bukan pengumuman pembukaan penjualan, bukan penawaran investasi, dan tidak menyatakan bahwa Mainnet atau presale telah aktif.

## Tokenomics

**Total supply: 260.000.000 VOIN**

Pembagian token mengikuti draf tokenomics yang disepakati pada **6 Desember 2026**:

| Alokasi | Persentase | Jumlah |
|---|---:|---:|
| Presale | 60% | 156.000.000 VOIN |
| Likuiditas | 15% | 39.000.000 VOIN |
| Ekosistem & rewards | 15% | 39.000.000 VOIN |
| Tim & pengembangan | 10% | 26.000.000 VOIN |
| **Total** | **100%** | **260.000.000 VOIN** |

Alokasi di atas adalah acuan dokumentasi proyek. Penguncian, vesting, distribusi, dan penggunaan setiap alokasi harus dibuktikan melalui implementasi kontrak dan pengujian yang sesuai; tabel ini sendiri bukan bukti bahwa token telah diterbitkan atau dialokasikan on-chain.

## Rencana pembagian presale — 10 batch

Alokasi presale sebesar **156.000.000 VOIN** direncanakan terbagi rata menjadi 10 batch. Setiap batch memiliki kuota **15.600.000 VOIN** (10% dari alokasi presale, atau 6% dari total supply).

| Batch | Kuota | Harga rencana per VOIN |
|---:|---:|---:|
| 1 | 15.600.000 VOIN | US$0,01 |
| 2 | 15.600.000 VOIN | US$0,02 |
| 3 | 15.600.000 VOIN | US$0,03 |
| 4 | 15.600.000 VOIN | US$0,04 |
| 5 | 15.600.000 VOIN | US$0,05 |
| 6 | 15.600.000 VOIN | US$0,06 |
| 7 | 15.600.000 VOIN | US$0,07 |
| 8 | 15.600.000 VOIN | US$0,08 |
| 9 | 15.600.000 VOIN | US$0,09 |
| 10 | 15.600.000 VOIN | US$0,10 |
| **Total** | **156.000.000 VOIN** | — |

Perpindahan batch setelah kuota batch sebelumnya terpenuhi merupakan **aturan yang direncanakan** dan wajib diverifikasi melalui pengujian kontrak. Harga dan kuota di tabel ini adalah parameter draf untuk konsistensi dokumentasi dan simulasi Testnet, bukan harga transaksi Mainnet yang sedang berlaku.

## Parameter dan batasan pengujian

- Target internal untuk kesiapan pengujian teknis: **15 Desember 2026**. Tanggal ini bukan tanggal pembukaan penjualan.
- Pengujian pembelian, pembayaran, konversi nilai BNB/USD, dan pencatatan transaksi dilakukan di Testnet dengan aset uji atau mock price feed.
- Nilai BNB/USD untuk pengujian harus dapat dikonfigurasi. Nilai contoh tidak boleh dianggap sebagai harga pasar real-time atau sumber harga produksi.
- Jangan mengirim dana sungguhan ke kontrak atau alamat yang digunakan dalam pengujian.
- Alamat treasury adalah alamat penerima yang dikonfigurasi terpisah; alamat treasury bukan alamat kontrak presale.
- Alamat kontrak hanya dianggap tersedia setelah proses deployment pada jaringan yang dipilih berhasil dan alamatnya diverifikasi melalui transaksi serta explorer jaringan tersebut.

## Menjalankan node lokal

1. Clone repository ini.
2. Install dependensi Python:

   ```bash
   pip install -r requirements.txt
   pip install flask flask-cors
   ```

3. Jalankan node lokal:

   ```bash
   python node.py
   ```

4. Buka `index.html` di browser untuk melihat dashboard pengembangan.

> Menjalankan node lokal atau membuka dashboard tidak dengan sendirinya menghubungkan aplikasi ke blockchain publik, menjalankan konsensus terdistribusi, atau membuktikan bahwa presale on-chain telah aktif.

## Keamanan dan verifikasi

Repository ini mencantumkan penggunaan validasi tanda tangan ECDSA dan ML-DSA sebagai bagian dari arah pengembangan keamanan. Status penerapan, integrasi, dan ketahanan implementasinya tetap harus dibuktikan melalui pengujian teknis dan audit independen.

Sebelum komponen apa pun dinyatakan siap, lakukan sekurang-kurangnya:
- pengujian unit dan integrasi untuk seluruh alur transaksi;
- verifikasi chain ID, alamat kontrak, event, dan receipt transaksi;
- pengujian batas kuota, batch, nilai minimum/maksimum, serta kondisi gagal;
- pengujian keamanan kontrak dan backend, termasuk kontrol akses dan penanganan transaksi berulang;
- audit independen sebelum penggunaan pada jaringan produksi.

**Catatan:** README ini menyelaraskan dokumentasi tokenomics dengan draf 6 Desember 2026. Kode kontrak, konfigurasi deployment, test, dan dashboard belum otomatis berubah hanya karena README diperbarui. Semua komponen tersebut perlu dicocokkan dan diuji secara terpisah.


## Spesifikasi kontrak Presale

Dokumen [PRESALE_CONTRACT_SPEC.md](docs/PRESALE_CONTRACT_SPEC.md) merangkum lifecycle penutupan penjualan, rekonsiliasi, finalisasi ledger buyer, awal distribusi, dan claim 3 Term 40% / 30% / 30%. Dokumen tersebut adalah spesifikasi review, bukan bukti bahwa kontrak Solidity saat ini sudah menerapkan aturan tersebut.

Kontrak Solidity yang ada masih memiliki blocker penting pada rekonsiliasi, vesting 3 Term, valuasi pembayaran, oracle harga, dan pembuktian cadangan token. Karena itu, kontrak tersebut belum boleh dianggap siap produksi atau digunakan menerima dana.

## Simulasi presale lokal (tanpa pembayaran nyata)

Repository menyediakan simulator in-memory untuk memeriksa hitungan batch, batas pembelian, pencatatan order fiktif, dan pembagian klaim 40% / 30% / 30%. Simulator ini bukan payment gateway dan bukan implementasi presale on-chain.

Jalankan dengan Node.js:

```bash
node scripts/presale-simulator.js --self-test
node scripts/presale-simulator.js --demo
```

Batasan penting:
- Semua data hanya tersimpan di memori proses dan hilang saat proses selesai.
- Gunakan ID pembeli fiktif `SIM-BUYER-...`; jangan masukkan alamat wallet atau data pribadi.
- Label BNB, USDT, dan USDC hanya simulasi metode pembayaran; tidak ada pembayaran yang diterima.
- Tidak ada wallet, private key, RPC, payment provider, token transfer, atau transaksi blockchain.
- Klaim Term hanya mencatat simulasi; tidak memindahkan token.
- Presale simulasi harus ditutup dan direkonsiliasi terlebih dahulu; total order, entitlement buyer, dan penjualan batch harus sama.
- Setelah finalisasi, pembelian baru ditolak. Distribusi dimulai melalui langkah simulasi terpisah setelah rekonsiliasi.
- Claim Term 1, 2, dan 3 dicatat secara terpisah dan masing-masing hanya sekali per buyer.
- Simulator tidak menetapkan tanggal atau jadwal pembukaan Term dan tidak mengukur batas kalender 12 bulan; periode tersebut harus dihitung dari peristiwa awal distribusi resmi yang kelak ditetapkan dalam dokumen final.
- Simulator tidak membuktikan kontrak Solidity, backend, atau sistem pembayaran siap digunakan.


## Simulasi estimasi aset multi-chain menuju BSC

Dokumen [MULTICHAIN_QUOTE_FLOW.md](docs/MULTICHAIN_QUOTE_FLOW.md) menjelaskan model desain: BSC tetap menjadi jaringan tujuan pencatatan, sedangkan ETH (Ethereum), SOL (Solana), dan BTC (Bitcoin) hanya dimodelkan sebagai aset sumber untuk kalkulasi estimasi. Perpindahan lintas jaringan tidak terjadi otomatis.

Jalankan kalkulator offline:

```bash
node scripts/multichain-quote-simulator.js --self-test
```

Kalkulator ini hanya memakai harga aset dan estimasi biaya ilustratif yang dimasukkan secara eksplisit. Ia tidak mengambil harga pasar, menghubungkan wallet, mengirim aset, memakai bridge, menerima pembayaran, memverifikasi settlement, atau membuat entitlement buyer. Hasilnya adalah **quote simulasi saja**, bukan harga final atau transaksi pembelian.


## Customer Inbox & Updates (preview)

File [inbox.html](inbox.html) menyediakan preview statis pusat pemberitahuan pelanggan: pengumuman proyek, informasi akun, dan notifikasi keamanan. Pesan di dalamnya adalah data contoh, bukan pesan resmi atau data akun aktif.

Dokumen [CUSTOMER_INBOX_AND_ACTIVITY_SPEC.md](docs/CUSTOMER_INBOX_AND_ACTIVITY_SPEC.md) menjelaskan rancangan Inbox, riwayat pembelian per akun, status verifikasi bertahap, jejak audit, serta batas penggunaan tanda tangan digital. Halaman dashboard dan website utama belum diubah; preview ini belum terhubung ke login, database, wallet, atau transaksi.


## Customer Account Center (UI preview)

File [customer-account-center.html](customer-account-center.html) menyatukan Overview, Inbox & Updates, Purchase History, Allocation & Claim Status, dan Account Security dalam satu tampilan responsif. Gaya visual mengikuti dashboard VOIN yang sudah ada.

Halaman ini berdiri sendiri dan **belum dihubungkan ke login, database, atau catatan pelanggan**. Angka dan pesan yang tampil adalah placeholder/sample; tidak ada saldo, pembelian, entitlement, atau klaim nyata. Link menuju `dashboard.html` hanya membuka dashboard yang sudah ada. Alur Wallet Connection pada dashboard tidak diubah oleh prototipe ini.

Lihat [CUSTOMER_INBOX_AND_ACTIVITY_SPEC.md](docs/CUSTOMER_INBOX_AND_ACTIVITY_SPEC.md) untuk rancangan data dan kontrol keamanan. Integrasi backend atau transaksi nyata bukan bagian dari perubahan ini.


## Customer Center database foundation

Skema PostgreSQL terisolasi untuk profil pelanggan dan Inbox tersedia di [migrations/001_customer_center.sql](migrations/001_customer_center.sql). Batas integrasi, konfigurasi koneksi, dan kontrak autentikasi server dijelaskan di [CUSTOMER_CENTER_DATABASE_FOUNDATION.md](docs/CUSTOMER_CENTER_DATABASE_FOUNDATION.md). Skema ini belum diterapkan ke database aktif; pemilihan provider dan autentikasi server-side masih diperlukan. Tidak ada perubahan pada wallet connection, dashboard, website utama, atau production.
