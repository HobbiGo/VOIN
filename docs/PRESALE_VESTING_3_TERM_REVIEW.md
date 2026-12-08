# Review Spesifikasi Presale–Vesting VOIN: 3 Term / Maksimal 12 Bulan

Status dokumen: rancangan spesifikasi dan hasil pemeriksaan statis. Bukan instruksi deployment, bukan persetujuan pembukaan penjualan, dan bukan bukti kesiapan kontrak produksi.

## 1. Aturan konsep yang telah disetujui

Setelah periode Presale berakhir dan seluruh catatan pembelian direkonsiliasi:

1. Hak token setiap pembeli dihitung dari catatan pembelian yang tervalidasi.
2. Distribusi hak token Presale dibagi menjadi tiga tahap klaim: **Term 1, Term 2, dan Term 3**.
3. Ketiga Term secara keseluruhan harus selesai dalam waktu **maksimal 12 bulan sejak tanggal distribusi resmi dimulai**.
4. Distribusi boleh selesai lebih cepat apabila seluruh syarat dan kewajiban distribusi telah terpenuhi.
5. Persentase dan jadwal setiap Term harus ditetapkan dan diungkapkan sebelum pembelian; tidak boleh diubah sepihak setelah pembeli memperoleh hak.
6. Token yang belum dapat diklaim tetap menjadi hak pembeli dan harus dapat direkonsiliasi.
7. Penyelesaian seluruh klaim tidak otomatis menjamin token dapat diperdagangkan, jaringan produksi siap, atau token akan diterima/listing di exchange. Semua itu merupakan pemeriksaan dan keputusan terpisah.

## 2. Ringkasan status: sudah ada, belum ada, dan belum terbukti

| Komponen | Status pemeriksaan | Keterangan |
|---|---|---|
| Total supply 260 juta VOIN | Tercantum di konfigurasi/dokumentasi | Perlu verifikasi on-chain terpisah |
| Alokasi Presale 156 juta VOIN | Tercantum di konfigurasi/dokumentasi | Sama dengan 60% total supply |
| 10 batch × 15,6 juta VOIN | Ada di kontrak Presale | Total 156 juta |
| Perpindahan batch otomatis saat kuota tepat terpenuhi | Ada di kontrak | Pembelian yang melampaui sisa batch ditolak, tidak dipecah otomatis |
| Tiga Term klaim Presale | **BELUM ADA** | Belum diterapkan pada kontrak Vesting |
| Persentase Term 1/2/3 | **BELUM DITETAPKAN** | Jangan mengasumsikan ⅓ per Term |
| Batas keseluruhan maksimal 12 bulan | **BELUM ADA** | Belum ditegakkan oleh kontrak |
| Distribusi dapat selesai lebih cepat | **BELUM ADA** | Belum ada aturan finalisasi tiga Term |
| Tanggal mulai distribusi resmi | **BELUM ADA** | Belum ada proses finalisasi Presale yang menetapkannya |
| Rekonsiliasi akhir seluruh pembelian | **BELUM ADA** | Belum ada langkah finalisasi dan pemeriksaan kewajiban |
| Pemeriksaan kecukupan saldo untuk seluruh hak buyer | **BELUM TERBUKTI** | Harus diuji terhadap total kewajiban dan saldo aktual |
| Perlindungan hak atas token yang belum diklaim | **BELUM DIDEFINISIKAN UNTUK 3 TERM** | Perlu aturan saldo hak dan penanganan klaim terlambat |
| Listing/perdagangan di exchange | **BUKAN FITUR KONTRAK VESTING** | Tidak dijamin oleh selesainya klaim; bergantung pada proses terpisah |

Istilah **BELUM TERBUKTI** berarti bukti yang tersedia belum cukup untuk menyatakan fitur tersebut aman atau berfungsi. Istilah ini tidak boleh ditafsirkan sebagai bukti bahwa fitur pasti gagal.

## 3. Parameter yang belum boleh diasumsikan

Dokumen sumber yang diperiksa belum menetapkan hal-hal berikut secara cukup jelas:

- Persentase alokasi Term 1, Term 2, dan Term 3. Jumlah ketiganya harus 100%, tetapi **tidak diasumsikan sama rata**.
- Tanggal dimulainya distribusi resmi dan definisi kejadian yang menetapkannya.
- Jadwal atau kondisi pembukaan klaim masing-masing Term.
- Perlakuan atas klaim yang tidak diambil pembeli sampai batas 12 bulan. Hak pembeli tidak boleh dianggap hangus tanpa dasar hukum dan ketentuan yang jelas.
- Proses koreksi jika rekonsiliasi pembelian menemukan selisih atau kesalahan.
- Cara menangani pembelian yang sudah mencatat alokasi pada Vesting sebelum Presale ditutup.
- Cara menangani Presale yang dihentikan, dibatalkan, atau tidak mencapai seluruh kuota.

Nilai-nilai tersebut harus diselaraskan dengan tokenomics resmi dan ditinjau secara independen sebelum spesifikasi dapat dianggap final.

## 4. Hasil pencocokan dengan kode saat ini

### `voinpresale.sol`

**Sudah ada menurut pemeriksaan kode:**
- Menginisialisasi 10 batch, masing-masing 15.600.000 VOIN; total alokasi 156.000.000 VOIN.
- Batch berikutnya diaktifkan otomatis ketika batch saat ini tepat mencapai kuotanya.
- Pembelian yang melebihi sisa kuota batch saat ini ditolak; kode tidak membagi satu pembelian ke sisa batch lalu batch berikutnya.
- `addAllocation` dipanggil pada setiap pembelian dan mencatat alokasi ke kontrak Vesting pada saat itu.

**Belum ada / perlu diperbaiki atau ditinjau:**
- Fungsi finalisasi/penutupan Presale yang merekonsiliasi seluruh pembelian.
- Penetapan satu tanggal awal distribusi resmi yang dapat diaudit.
- Pemeriksaan akhir bahwa total kewajiban pembeli sesuai dengan alokasi yang tersedia.
- Aturan eksplisit untuk pembelian ketika kuota batch hampir habis dan pembelian melampaui sisa kuota, jika perilaku yang diinginkan memang berbeda dari penolakan saat ini.

### `voinvesting.sol`

**Sudah ada menurut pemeriksaan kode:**
- Satu `vestingStart` dan satu `vestingDuration` global.
- Perhitungan vesting linear tunggal.
- Pencatatan `batchAllocationByWallet` per wallet dan batch.
- Fungsi klaim yang bergantung pada saldo token tersedia di kontrak Vesting.

**Belum ada / perlu diperbaiki atau ditinjau:**
- Tiga jadwal klaim terpisah untuk Term 1, Term 2, dan Term 3.
- Persentase dan waktu pembukaan setiap Term.
- Penegakan batas maksimal 12 bulan untuk keseluruhan tiga Term.
- Aturan penyelesaian lebih cepat dengan tetap mempertahankan seluruh hak buyer.
- Aturan hak token yang belum diklaim dan rekonsiliasi per buyer.
- Penggunaan data batch dalam perhitungan hak klaim, jika memang batch perlu menentukan jadwal khusus.
- Variabel cliff khusus. Pemeriksaan sebelumnya tidak menemukan cliff terpisah pada kontrak ini.
- Bukti bahwa saldo kontrak cukup untuk memenuhi seluruh kewajiban klaim yang tercatat.

### `contract_config.js`

**Sudah ada:** ABI yang memuat fungsi/jadwal Vesting global, alokasi, jumlah yang diklaim, dan fungsi klaim tunggal.

**Belum ada:** ABI dan parameter untuk Term 1–3, tanggal awal distribusi resmi, status finalisasi, dan informasi rekonsiliasi tiga Term.

### README dan dokumen

- README pada branch dokumentasi telah diselaraskan dengan alokasi tokenomics yang diperbarui.
- Spesifikasi tiga Term sekarang dicatat dalam dokumen ini.
- Dokumentasi tidak berarti fitur tersebut sudah diterapkan di Solidity atau aktif di jaringan.

## 5. Daftar pekerjaan yang masih diperlukan

Daftar berikut adalah pekerjaan spesifikasi, rekayasa, dan validasi yang belum selesai. Tidak ada angka atau aturan baru yang boleh dimasukkan sebelum sumbernya dikonfirmasi.

### A. Selesaikan spesifikasi terlebih dahulu
- [ ] Temukan atau tetapkan melalui proses persetujuan yang sah persentase Term 1, Term 2, dan Term 3.
- [ ] Pastikan jumlah persentase ketiganya tepat 100%.
- [ ] Definisikan tanggal mulai 12 bulan dan peristiwa yang memicunya.
- [ ] Definisikan jadwal/kondisi klaim setiap Term.
- [ ] Definisikan penyelesaian lebih cepat dan pastikan tidak mengurangi hak pembeli.
- [ ] Definisikan perlakuan klaim yang belum diambil dan mekanisme koreksi data.
- [ ] Dokumentasikan seluruh aturan secara konsisten di tokenomics, README, dan spesifikasi kontrak.

### B. Desain teknis untuk ditinjau
- [ ] Rancang proses finalisasi Presale dan rekonsiliasi pembelian.
- [ ] Rancang pencatatan hak buyer per Term yang dapat diaudit.
- [ ] Rancang pencegahan klaim ganda dan klaim melebihi hak.
- [ ] Rancang pemeriksaan bahwa saldo token yang benar-benar tersedia mencukupi seluruh kewajiban.
- [ ] Rancang kontrol akses, event log, penanganan kesalahan, dan pemulihan yang aman.
- [ ] Tinjau kompatibilitas dengan alokasi yang telah dicatat oleh kontrak saat ini sebelum mempertimbangkan migrasi.

### C. Pengujian dan pemeriksaan independen
- [ ] Buat pengujian unit dan integrasi untuk seluruh skenario tiga Term.
- [ ] Uji batas waktu 12 bulan, penyelesaian lebih cepat, dan kondisi waktu yang tidak valid.
- [ ] Uji rekonsiliasi total pembelian, total hak, total klaim, dan sisa hak per buyer.
- [ ] Uji saldo tidak cukup, transaksi gagal, klaim berulang, dan akses tanpa izin.
- [ ] Jalankan seluruh pengujian hanya pada lingkungan lokal/Testnet dengan aset uji.
- [ ] Dapatkan tinjauan keamanan independen dan tinjauan hukum sebelum penggunaan produksi apa pun.

## 6. Batas lingkup perubahan pada tahap ini

Perubahan yang dilakukan pada tahap ini hanya dokumentasi. Kontrak Solidity, parameter pembayaran/harga, alamat jaringan, konfigurasi Mainnet, dan mekanisme penerimaan dana tidak diubah. Tidak ada deployment atau transaksi yang dilakukan.

Jangan menafsirkan daftar pekerjaan di atas sebagai izin untuk mengaktifkan penjualan, mengumpulkan dana, atau melakukan deployment.

## 7. Checklist validasi untuk peninjau independen

- [ ] Persentase Term 1 + Term 2 + Term 3 = 100% dan bersumber dari dokumen yang disetujui.
- [ ] Total masa distribusi tiga Term tidak melebihi 12 bulan sejak tanggal mulai yang terdefinisi.
- [ ] Penyelesaian lebih cepat tidak mengurangi hak pembeli.
- [ ] Setiap pembeli dapat merekonsiliasi total hak, jumlah yang telah diklaim, dan sisa hak.
- [ ] Tidak ada klaim ganda atau klaim melebihi hak.
- [ ] Total kewajiban klaim tidak melebihi token yang tersedia.
- [ ] Perubahan aturan memiliki otorisasi, pengumuman, dan jejak audit yang memadai.
- [ ] Seluruh pengujian dilakukan pada lingkungan lokal/Testnet dengan aset uji; tidak menggunakan dana sungguhan.
