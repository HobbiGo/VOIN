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

## 2. Parameter yang belum boleh diasumsikan

Dokumen sumber yang diperiksa belum menetapkan hal-hal berikut secara cukup jelas:

- Persentase alokasi Term 1, Term 2, dan Term 3. Jumlah ketiganya harus 100%, tetapi **tidak diasumsikan sama rata**.
- Tanggal dimulainya distribusi resmi dan definisi kejadian yang menetapkannya.
- Apakah klaim dibuka pada tanggal tetap, setelah verifikasi, atau dengan syarat lain yang diumumkan sebelumnya.
- Perlakuan atas klaim yang tidak diambil pembeli sampai batas 12 bulan. Hak pembeli tidak boleh dianggap hangus tanpa dasar hukum dan ketentuan yang jelas.
- Proses koreksi jika rekonsiliasi pembelian menemukan selisih atau kesalahan.

Nilai-nilai tersebut harus diselaraskan dengan tokenomics resmi dan ditinjau secara independen sebelum spesifikasi dapat dianggap final.

## 3. Hasil pencocokan dengan kode saat ini

### `voinpresale.sol`

- Menginisialisasi 10 batch, masing-masing 15.600.000 VOIN; total alokasi 156.000.000 VOIN.
- Batch berikutnya diaktifkan otomatis ketika batch saat ini tepat mencapai kuotanya.
- Pembelian yang melebihi sisa kuota batch saat ini akan ditolak; kode tidak membagi satu pembelian ke sisa batch lalu batch berikutnya.
- Tidak ditemukan fungsi finalisasi/penutupan Presale yang merekonsiliasi semua pembelian dan menetapkan tanggal awal distribusi.
- `addAllocation` dipanggil pada setiap pembelian dan mencatat alokasi ke kontrak Vesting pada saat itu.

### `voinvesting.sol`

- Saat ini menggunakan satu `vestingStart` dan satu `vestingDuration` global.
- Perhitungan saat ini adalah vesting linear tunggal; belum ada tiga Term terpisah.
- `batchAllocationByWallet` mencatat jumlah per batch, tetapi nilai batch tersebut tidak digunakan dalam perhitungan `vestedAmount`.
- Tidak ditemukan variabel cliff khusus, jadwal klaim per Term, maupun batas penyelesaian tiga Term maksimal 12 bulan.
- Fungsi klaim bergantung pada saldo token yang tersedia di kontrak Vesting. Pencatatan alokasi saja tidak membuktikan bahwa kontrak memiliki saldo yang cukup untuk memenuhi seluruh hak tercatat.

### `contract_config.js`

- ABI Vesting yang dicantumkan hanya memuat jadwal global, jumlah alokasi, jumlah yang telah diklaim, dan fungsi klaim tunggal.
- Belum ada definisi ABI atau parameter untuk Term 1–3 maupun tanggal awal distribusi resmi.

### README

- Branch dokumentasi tokenomics telah memuat pembagian token yang diperbarui.
- Spesifikasi tiga Term ini perlu menjadi dokumen terpisah sampai persentase, tanggal, dan aturan rinci telah disahkan.

## 4. Isu yang wajib diselesaikan sebelum perubahan kontrak

1. Tetapkan persentase ketiga Term berdasarkan dokumen resmi; jangan mengarang angka atau menganggap ⅓ per Term.
2. Tetapkan definisi tanggal mulai 12 bulan dan bukti pencatatan tanggal tersebut.
3. Tetapkan rekonsiliasi pembelian per wallet dan total kewajiban token sebelum distribusi dimulai.
4. Pastikan total hak yang tercatat tidak pernah melebihi saldo token yang benar-benar tersedia untuk memenuhi hak tersebut.
5. Tentukan bagaimana alokasi yang sudah tercatat saat pembelian diperlakukan apabila Presale berakhir, dibatalkan, atau terdapat koreksi data.
6. Pastikan aturan klaim yang telah diumumkan tidak dapat diubah sepihak dan seluruh perubahan memiliki jejak audit.
7. Lakukan tinjauan hukum dan audit keamanan independen sebelum penggunaan apa pun di luar simulasi Testnet.

## 5. Batas lingkup perubahan pada tahap ini

Dokumen ini hanya mencatat spesifikasi dan ketidaksesuaian yang ditemukan. Kontrak Solidity, parameter pembayaran/harga, alamat jaringan, konfigurasi Mainnet, dan mekanisme penerimaan dana tidak diubah. Tidak ada deployment atau transaksi yang dilakukan.

## 6. Checklist validasi untuk peninjau independen

- [ ] Persentase Term 1 + Term 2 + Term 3 = 100% dan bersumber dari dokumen yang disetujui.
- [ ] Total masa distribusi tiga Term tidak melebihi 12 bulan sejak tanggal mulai yang terdefinisi.
- [ ] Penyelesaian lebih cepat tidak mengurangi hak pembeli.
- [ ] Setiap pembeli dapat merekonsiliasi total hak, jumlah yang telah diklaim, dan sisa hak.
- [ ] Tidak ada klaim ganda atau klaim melebihi hak.
- [ ] Total kewajiban klaim tidak melebihi token yang tersedia.
- [ ] Perubahan aturan memiliki otorisasi, pengumuman, dan jejak audit yang memadai.
- [ ] Seluruh pengujian dilakukan pada lingkungan lokal/Testnet dengan aset uji; tidak menggunakan dana sungguhan.
