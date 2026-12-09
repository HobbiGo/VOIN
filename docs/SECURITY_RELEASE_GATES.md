# VOIN Security Release Gates

Status ini mendokumentasikan pemeriksaan kode pada branch `feature/voin-presale-security-fix`.
Status ini bukan sertifikasi keamanan dan bukan persetujuan peluncuran.

## Perbaikan kode pada branch

- Verifier presale hanya menerima event kanonis `TokensPurchasedFor`; event legacy tidak dipakai untuk menentukan penerima.
- Identitas payer dicocokkan dengan pengirim transaksi; beneficiary disimpan sebagai field terpisah.
- Batas pembelian per wallet/batch dibaca berdasarkan beneficiary.
- Verifier mencocokkan aset dan jumlah pembayaran dengan transaksi BNB atau event ERC-20 Transfer ke Treasury.
- Verifier mencocokkan jumlah VOIN dengan harga batch tetap.
- Pemeriksaan replay dan kuota memerlukan callback database persisten. Tanpa callback tersebut verifier menolak bekerja.
- Worker mensyaratkan alamat kontrak non-zero dan bytecode terpasang sebelum menyatakan konfigurasi presale tersedia.
- Worker tidak lagi menyimpulkan presale aktif hanya dari Chain ID.
- Konfigurasi Python menerima alias environment yang sama dengan Worker dan hanya menerima RPC HTTPS.
- Kredensial Hardhat dipisahkan untuk Testnet; konfigurasi Mainnet tidak memuat signer.
- Docker diselaraskan ke Python 3.13 dan port 5000; Gunicorn ditambahkan dan database node diarahkan ke volume persisten.
- CI menjalankan tes Python, tes Worker, pemeriksaan sintaks, dan Docker build tanpa publish.

## Gerbang yang belum lulus

1. **Database transaksi produksi belum terintegrasi.** Callback pemeriksaan replay dan quota harus diimplementasikan dengan constraint unik transaction hash serta update quota beneficiary yang atomik. Jangan mengaktifkan pembelian selama gerbang ini belum lulus.
2. **Environment deployment belum diverifikasi.** Alamat Token, Presale, Vesting, Treasury, event topic0, daftar aset pembayaran, Chain ID, dan RPC harus divalidasi terhadap jaringan yang dipilih.
3. **Kecocokan bytecode belum dibuktikan.** Gunakan skrip read-only `npm run verify:testnet-bytecode` pada lingkungan audit yang sudah memiliki alamat kontrak Testnet yang diketahui. Skrip hanya membandingkan runtime bytecode; hasilnya tidak membuktikan keamanan atau kepemilikan kontrak.
4. **Kontrak Testnet lama belum dinyatakan cocok.** Riwayat pemeriksaan sebelumnya menemukan perbedaan selector dan event antara deployment lama dan source branch. Sampai bytecode cocok, deployment tersebut harus diperlakukan sebagai kontrak berbeda.
5. **Audit independen belum dilakukan.** Minta pemeriksaan pihak ketiga atas source final, compiler settings, deployment bytecode, oracle configuration, vesting, ownership, treasury, dan proses rekonsiliasi.
6. **Branch protection belum dikonfirmasi aktif.** Wajibkan review dan CI hijau sebelum perubahan dapat digabungkan ke branch utama.

## Batasan verifier

Verifikasi on-chain adalah pemeriksaan bukti transaksi, bukan proses rekonsiliasi lengkap. Penyimpanan akhir wajib memastikan transaction hash hanya diproses sekali dan pembatasan beneficiary/batch diperbarui secara atomik. Jangan mengandalkan callback read-only sebagai pengganti transaksi database atomik.

## Hasil yang diperlukan sebelum status siap

- Seluruh workflow CI pada commit final sukses.
- Integrasi database diuji untuk replay, race condition, dan batas beneficiary.
- Worker/backend diuji dengan konfigurasi valid dan konfigurasi sengaja salah.
- Bytecode Testnet cocok untuk ketiga kontrak dan referensi Token pada Vesting cocok.
- Rekonsiliasi event, pembayaran, dan alokasi Vesting selesai.
- Audit independen ditutup tanpa temuan kritis/tinggi yang belum diselesaikan.
- Persetujuan rilis dan kontrol akses branch tercatat.

**Kesimpulan:** status tetap **NOT READY** sampai seluruh gerbang yang belum lulus di atas ditutup dan dibuktikan.
