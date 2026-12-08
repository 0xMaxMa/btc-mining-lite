# btc-mining-lite

CLI ภาษา Rust สำหรับขุด Bitcoin แบบ solo ด้วย CPU และเปิด GPU ให้ช่วยขุดได้ โปรแกรมขอ block template จาก Bitcoin Core สร้าง coinbase สำหรับที่อยู่รับรางวัล ใส่ธุรกรรมตามลำดับใน template และส่งบล็อกที่ผ่าน proof of work กลับด้วย `submitblock` การทดลองบน regtest เห็นผลได้เร็ว ส่วนโอกาสพบบล็อกบน mainnet ด้วย CPU เครื่องเดียวต่ำมาก

## ขุด solo บนเครื่องเดียว

จากไดเรกทอรีโปรเจกต์บน macOS, Linux หรือ Windows (ดูหัวข้อ Windows ด้านล่าง) ที่มี Rust 1.95 ขึ้นไปและ Make รันคำสั่งเดียว

```sh
make solo
```

คำสั่งนี้ build CLI เลือก Bitcoin Core ที่ติดตั้งไว้ หรือดาวน์โหลดไบนารีทางการที่จำเป็นพร้อมตรวจ SHA-256 ลงใน `./datadir` จากนั้นเริ่มโหนด mainnet สำหรับโปรเจกต์ สร้างกระเป๋าครั้งแรก และเปิด dashboard ใน tmux ชื่อ `btc-mining-lite` เครื่องที่ไม่มี tmux จะเห็น dashboard ใน terminal ปัจจุบัน ใช้ `make solo` อีกครั้งเพื่อเปิด session เดิม

ข้อมูลสำหรับรันโปรเจกต์อยู่ใน `datadir/` ภายใต้ไดเรกทอรีโปรเจกต์ ได้แก่ `node/` สำหรับสถานะเชนและ RPC cookie, `wallet-mainnet.txt` สำหรับกระเป๋า และ `miner-mainnet.log` สำหรับ log ของ miner ไดเรกทอรีนี้อยู่ใน `.gitignore` และควรเก็บไว้เมื่ออัปเดตซอร์สโค้ด

Bitcoin Core เก็บไฟล์บล็อกแบบ pruned เป้าหมาย 2 GiB และใช้ดิสก์เพิ่มสำหรับฐานข้อมูล UTXO กับดัชนี ตั้ง dbcache 256 MiB, script verification 1 thread และลดลำดับความสำคัญของโหนด ระบบยังต้องดาวน์โหลดและตรวจบล็อกย้อนหลังหลายร้อย GB ในการซิงก์ครั้งแรก เวลาจริงขึ้นกับเครือข่ายและดิสก์ เมื่อปิดแล้วเปิดใหม่ Bitcoin Core ซิงก์ต่อจากข้อมูลใน `./datadir/node` [ข้อมูลการซิงก์และพื้นที่ของ Bitcoin Core](https://bitcoincore.org/en/download/)

Dashboard แสดง `SYNCING` พร้อมความคืบหน้า เมื่อโหนดพร้อม CLI จะขอ template และเปลี่ยนเป็น `MINING` อัตโนมัติ ดู CPU/RAM, miner, candidate block, รางวัลรวมค่าธรรมเนียม, mempool, 5 บล็อกล่าสุด และ 5 เหตุการณ์ล่าสุดในหน้าเดียว ข้อมูลทั้งหมดมาจากเครื่องและโหนดของคุณ อัตราค่าธรรมเนียมในตารางใช้เปอร์เซ็นไทล์ที่ 50 ถ่วงน้ำหนักตามขนาดธุรกรรม [Bitcoin Core getblockstats](https://bitcoincore.org/en/doc/29.0.0/rpc/blockchain/getblockstats/)

ใน tmux กด Ctrl+B แล้วกด D เพื่อออกโดยปล่อยให้รันต่อ กลับด้วย `tmux attach -t btc-mining-lite` กด Ctrl+C ใน dashboard เพื่อหยุดเฉพาะ miner ส่วนโหนดยังรันต่อเบื้องหลัง ใช้ `make stop` เพื่อหยุดทั้ง miner และโหนด คำสั่งนี้รอจน Bitcoin Core เขียนฐานข้อมูลเสร็จ ถ้าจะย้าย คัดลอก หรือ zip `./datadir/node` ให้รอจนขึ้น `Bitcoin Core stopped.` ก่อน

### Windows

รัน `make solo` และ `make stop` จาก Cygwin หรือ Git Bash เครื่องต้องมี Rust สำหรับ Windows (MSVC) Cygwin ไม่มีแพ็กเกจ Rust ที่ใช้ build โปรแกรม Windows ได้ จึงติดตั้งด้วย rustup ครั้งเดียว ทำใน PowerShell เพราะตัวติดตั้งถามคำถามและอาจขอสิทธิ์ admin

```powershell
curl.exe -sSfLo rustup-init.exe https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe
.\rustup-init.exe
```

ถ้ายังไม่มี Visual Studio ตัวติดตั้งจะเสนอให้ติดตั้งเครื่องมือที่จำเป็น (Visual Studio Community) ให้ตอบรับแล้วใช้การติดตั้งค่าเริ่มต้น ตรวจเงื่อนไขไลเซนส์ของ Visual Studio Community ก่อนใช้ในองค์กร จากนั้นปิดแล้วเปิด Cygwin ใหม่ และตรวจว่า `cargo --version` แสดงเวอร์ชัน [rustup บน Windows](https://rust-lang.github.io/rustup/installation/windows-msvc.html)

ก่อนเปลี่ยนจาก Docker มาใช้ `make solo` ให้รัน `make docker-down` ก่อน `make solo` ดาวน์โหลด Bitcoin Core สำหรับ Windows (`bitcoin-32.1-win64.zip`) พร้อมตรวจ SHA-256 แล้วเริ่ม `bitcoind.exe` แบบซ่อนหน้าต่างเบื้องหลังด้วยลำดับความสำคัญต่ำกว่าปกติ ค่าโหนดเหมือน macOS/Linux

บน Windows dashboard รันใน terminal ปัจจุบันเสมอ ไม่ใช้ tmux กด Ctrl+C หรือปิดหน้าต่างเพื่อหยุด miner ส่วนโหนดยังรันต่อจนสั่ง `make stop` ตัวขุด GPU เรียก CUDA ผ่านไดรเวอร์ NVIDIA ของ Windows โดยตรง จึงไม่ต้องให้ Docker หรือ WSL เข้าถึง GPU ส่วน dashboard ยังแสดง RAM และ Disk ของโหนดเป็น `n/a`

## รันด้วย Docker Compose

Compose รัน Bitcoin Core และ miner เป็นสอง container โดยใช้ `./datadir` บนเครื่องเดิม โหนดอ่าน chainstate จาก `./datadir/node` ส่วน miner ใช้ที่อยู่จาก `wallet-mainnet.txt` และเขียน `miner-mainnet.log` ลงในไดเรกทอรีเดียวกัน สำหรับการรันครั้งแรกบนไดเรกทอรีว่าง miner จะสร้างกระเป๋าให้เมื่อไม่ได้ตั้ง `BTC_ADDRESS`

**เมื่อย้ายจาก `make solo` ให้รัน `make stop`** แล้วรอให้ Bitcoin Core ปิดเสร็จก่อนเปิด Compose เพื่อให้มีโหนดเพียงตัวเดียวเขียนฐานข้อมูลชุดนี้ เมื่อย้ายกลับให้ใช้ `make docker-down` ก่อน ไฟล์ `.lock` ของ Bitcoin Core กันโหนดตัวที่สองข้ามระหว่าง Mac กับ Linux VM ของ Docker Desktop ไม่ได้ ถ้าสองโหนดเขียนโฟลเดอร์เดียวกัน ฐานข้อมูลจะเสียและต้องซิงก์ใหม่ `make docker-up` จึงหยุดทันทีถ้ายังมี bitcoind บนเครื่องใช้ `./datadir/node` อยู่ และ `make solo` ไม่เริ่มโหนดถ้ายังมี container ที่ mount โฟลเดอร์นี้ ไม่ว่าจะรันอยู่หรือหยุดไว้ การตรวจฝั่ง `make solo` ทำได้เมื่อ Docker เปิดอยู่

```sh
make docker-up
```

บน Windows ที่ใช้ Docker Desktop ให้รัน make จาก Cygwin หรือ Git Bash เพราะ Makefile ต้องใช้ sh และ awk ถ้ารันจาก PowerShell หรือ cmd จะหยุดพร้อมข้อความแจ้ง คำสั่งทั้งหมดใช้เหมือนกัน Make จะสร้างไดเรกทอรีด้วยพาธของ shell แล้วส่งพาธแบบ `C:/...` ให้ Docker Compose หากใช้รุ่นเดิมแล้วพบ `bind source path does not exist: /cygdrive/...` ให้รัน `make docker-up STATE_DIR=./datadir` จากไดเรกทอรีโปรเจกต์เพื่อใช้ข้อมูลเดิม

`make docker-up` อ่าน `./datadir/miner.json` ทุกครั้ง บน Windows (WSL2) และ Linux ที่มี NVIDIA ให้ตั้ง `"GPU": true` เพื่อขุดด้วย CPU และ GPU พร้อมกัน หรือ `"GPU": false` เพื่อขุดด้วย CPU อย่างเดียว ค่าเริ่มต้นคือ `false` หลังแก้ไฟล์ให้รัน `make docker-up` อีกครั้ง แล้วดูสถานะและอัตราแฮชใน `make docker-stat`

เปลี่ยนค่าเฉพาะครั้งนี้ได้ เช่น `make docker-up CORES=2 CPU_PERCENT=20` สำหรับการเรียก Compose โดยตรง ตัวอย่างนี้ใช้ CPU ส่วนการเปิด NVIDIA GPU โดยตรงต้องระบุทั้ง `-f docker-compose.yml -f docker-compose.gpu.yml` และเปิด GPU ใน config

```sh
(umask 077 && mkdir -p ./datadir/node)
CORES=2 CPU_PERCENT=20 docker compose up -d --build --wait
```

| การใช้งาน | คำสั่ง |
| --- | --- |
| ดู dashboard | `make docker-stat` (ออกด้วย Ctrl+P แล้ว Ctrl+Q เพื่อให้ miner ขุดต่อ) |
| ดู log แบบข้อความ | `tail -F ./datadir/miner-mainnet.log` |
| ตรวจโหนดและความสูงบล็อก | `docker compose exec node bitcoin-cli -datadir=/data/node getblockchaininfo` |
| หยุดทั้งสอง container | `docker compose down` |
| ใช้ไดเรกทอรีอื่น | `make docker-up STATE_DIR=/path/to/datadir` |

miner ติดต่อ Bitcoin Core ผ่านชื่อ service `node` บนเครือข่ายภายใน Compose และยืนยันตัวตนด้วย cookie ใน volume พอร์ต RPC เปิดเฉพาะภายในเครือข่ายนี้ หาก subnet ชนกับเครือข่ายที่ใช้อยู่ กำหนด `BTC_RPC_SUBNET` ตอนเริ่ม Compose ข้อมูลเชน กระเป๋า และ log ยังคงอยู่บน host หลัง `docker compose down` บน Docker Desktop ค่า CPU/RAM ใน dashboard เป็นค่าของ Linux VM ที่รัน container

## Makefile และกระเป๋ารับรางวัล

```sh
make help
make create-wallet
make run CORES=2 CPU_PERCENT=20
```

`make create-wallet` สุ่ม BIP39 seed phrase ภาษาอังกฤษ 24 คำด้วยตัวสร้างเลขสุ่มของระบบ สร้างที่อยู่รับรางวัลแบบ Native SegWit และแสดงเฉพาะที่อยู่กับตำแหน่งไฟล์กระเป๋า ไฟล์เริ่มต้นคือ `./datadir/wallet-mainnet.txt` เป็นข้อความธรรมดาที่เจ้าของอ่านเขียนได้ (0600) ให้เก็บสำเนา seed แบบออฟไลน์ ผู้ที่มี seed ใช้จ่ายเหรียญได้ คำสั่งปฏิเสธการเขียนทับกระเป๋าเดิม สำหรับกู้คืน ใช้ BIP39, passphrase ว่าง และใช้ derivation path ที่บันทึกในไฟล์ ซึ่งเป็น `m/84'/0'/0'/0/0` สำหรับ mainnet [BIP39](https://bips.dev/39/) · [BIP84](https://bips.dev/84/)

`make run` ใช้ที่อยู่จากไฟล์กระเป๋า หรือกำหนด `BTC_ADDRESS` เองได้ ปรับ `RPC_URL` และ `COOKIE` ได้เมื่อมีโหนดอยู่แล้ว ส่วน `make background` รัน miner แบบ detached, `make logs` ดู log และ `make check` ตรวจ format, lint และ tests

## เริ่มใช้งาน

ติดตั้ง Rust 1.95 ขึ้นไป และเปิด Bitcoin Core ที่เปิด RPC ไว้ (`bitcoind` หรือ Bitcoin Core GUI ที่ตั้ง `server=1`) สำหรับ mainnet ให้โหนดซิงก์เสร็จและเชื่อมต่อกับเครือข่ายก่อน ใช้ที่อยู่รับ Bitcoin ของคุณบนเครือข่ายเดียวกัน โปรแกรมต้องการเฉพาะที่อยู่สาธารณะ

```sh
cargo build --release --locked
./target/release/btc-mining-lite --address "$BTC_ADDRESS"
```

ตั้ง `BTC_ADDRESS` ให้เป็นที่อยู่รับรางวัลก่อนรัน ตัวอย่างนี้ใช้ 1 worker โดยให้ขุดประมาณ 25% ของเวลาหนึ่ง logical core หน้าจอ terminal อ่าน CPU รวมของเครื่อง, CPU แยกตาม logical core และ RAM ที่ใช้เทียบกับ RAM ทั้งหมดทุกวินาที แถบ CPU เปลี่ยนจากสีเขียวเป็นเหลืองและแดงตามการใช้งาน หากหน้าจอแสดงไม่ครบทุก core โปรแกรมเลือกแสดง core ที่ใช้งานสูงสุด ส่วนการขุดแสดงอัตราแฮชรายวินาที กราฟย้อนหลัง 24 ตัวอย่าง ความสูงบล็อก จำนวนธุรกรรม บล็อกที่โหนดรับหรือปฏิเสธ และเวลาที่รัน หยุดด้วย Ctrl+C

## ปรับ CPU และรันเบื้องหลัง

แก้ `./datadir/miner.json` เพื่อบันทึกจำนวน worker และเปอร์เซ็นต์ CPU ต่อ worker โดย Make และ Docker สร้างไฟล์ให้เมื่อเริ่ม miner ครั้งแรก หรือใช้ `make config` เพื่อสร้างก่อนรัน หากกำหนด `STATE_DIR` ไฟล์จะอยู่ที่ `$STATE_DIR/miner.json` ค่าเริ่มต้นคือ

```json
{
  "CORES": 1,
  "CPU_PERCENT": 25
}
```

`make run`, `make background`, `make solo` และ `make docker-up` ใช้ไฟล์เดียวกัน เช่น ถ้าบันทึก `CORES` เป็น 4 แล้วรัน `make docker-up CPU_PERCENT=20` จะได้ 4 workers ที่ 20% ต่อ worker โปรแกรมอ่านค่าตอนเริ่ม miner หลังแก้ไฟล์ให้รัน `make docker-up` อีกครั้ง สำหรับ native ให้เปิด miner ใหม่ (`make solo` จะกลับเข้า tmux เดิมถ้า session ยังอยู่) ถ้าใช้ Compose โดยตรงให้รัน `docker compose up -d --force-recreate --no-deps miner` เพื่อใช้ไฟล์ที่แก้

เมื่อเรียกไบนารีโดยตรง ลำดับของแต่ละค่าคือ flag `--cores` หรือ `--cpu-percent` ก่อนตัวแปรแวดล้อม ก่อนค่าในไฟล์ และสุดท้ายคือ 1 และ 25 ตามลำดับ โปรแกรมอ่าน `$STATE_DIR/miner.json` โดยใช้ `./datadir/miner.json` เป็นค่าปริยาย หรือเลือกเองด้วย `--config /path/to/miner.json`

ในกล่อง **SYSTEM** ค่า CPU และ RAM รวมทุกโปรเซสของระบบที่ miner มองเห็น บน macOS แบบ native คือทั้ง Mac ส่วน Docker Desktop คือ Linux VM ที่ Docker ใช้ บน macOS ค่า RAM คือหน้า active รวม wired แบบเดียวกับ htop จึงต่ำกว่า Memory Used ใน Activity Monitor ซึ่งรวมหน่วยความจำที่ถูกบีบอัดด้วย กล่อง **BITCOIN CORE** แสดง RAM ของโปรเซสโหนด โดย Linux และ Docker อ่าน `RssAnon` ซึ่งเป็นหน่วยความจำที่อยู่ใน RAM และไม่ได้อิงไฟล์ จึงแยกหน้าไฟล์ฐานข้อมูลที่ระบบเก็บไว้ใน RAM ออก ส่วน macOS แบบ native อ่าน `phys_footprint` ซึ่งอาจรวมหน่วยความจำที่ถูกบีบอัด ช่อง Disk วัดพื้นที่ที่ไดเรกทอรีข้อมูลเชนใช้ รวม blocks และ chainstate โดยสำรวจดิสก์ไม่เกินหนึ่งครั้งต่อสองนาที หากเชื่อมต่อโหนดระยะไกลหรืออ่านข้อมูลไม่ได้ จะแสดง `n/a` ส่วน **Uptime** เป็นเวลาตั้งแต่เริ่ม miner และแสดงวันเมื่อครบ 24 ชั่วโมง

```sh
./target/release/btc-mining-lite --address "$BTC_ADDRESS" \
  --cores 2 --cpu-percent 20 --background --log-file ./miner.log
tail -F ./miner.log
```

- `--cores 2` เปิด 2 hashing workers ระบบปฏิบัติการเลือก logical core ให้แต่ละ worker
- `--cpu-percent 20` สลับขุดและพักในช่วงเวลาสั้น ๆ เป้าหมายเฉลี่ยสำหรับ 2 workers รวมกันประมาณ 0.4 logical core ภาระจาก RPC และการประกอบ template เพิ่มขึ้นได้ชั่วคราว
- `--background` บน macOS/Linux แสดง PID แล้วคืน terminal ปิด terminal ได้ หยุดด้วย `kill -TERM <PID>` ตามคำสั่งที่โปรแกรมพิมพ์ Ctrl+C ใน `tail` จะหยุดเฉพาะการดู log
- Log มีเวลามาตรฐาน UTC บันทึกการเปลี่ยนงาน การส่งบล็อก และสถิติ CPU/RAM ของเครื่องพร้อมอัตราแฮชทุก 30 วินาที โหมดไฟล์เก็บ log ปัจจุบันและไฟล์ย้อนหลัง `.1` ขนาดประมาณไฟล์ละ 8 MiB ถ้าไม่ได้ระบุชื่อไฟล์ในโหมดเบื้องหลัง โปรแกรมใช้ `btc-mining-lite.log` ในไดเรกทอรีปัจจุบัน
- `--plain` แสดง log แบบบรรทัดสำหรับ pipe หรือ service manager โปรแกรมเลือกโหมดนี้อัตโนมัติเมื่อ stderr ถูก redirect

## ขุดด้วย CPU และ GPU เบื้องหลัง

GPU เป็นตัวเลือกเสริม CPU และ GPU ขอ extra nonce คนละค่าจากตัวนับเดียวกัน เมื่อ GPU พบคำตอบ โปรแกรมตรวจ hash ซ้ำบน CPU ก่อนส่งบล็อก กล่อง SYSTEM แสดงรุ่น GPU และจำนวนคอร์ที่ตรวจได้ บน Docker Desktop ของ Mac เมื่อเปิดผ่าน Make จะแสดงการ์ดของเครื่องพร้อมป้าย Mac ส่วน SOLO MINER แสดงสถานะ GPU ตลอดเวลา เมื่อเปิดสำเร็จจะแสดงรุ่นการ์ดและ hashrate แยก CPU/GPU เมื่อปิดจะแสดงเหตุผล ไฟล์ config เดิมที่มีเฉพาะค่า CPU ใช้ต่อได้

| เครื่อง | คำสั่ง | ทำงานเบื้องหลัง |
| --- | --- | --- |
| Windows WSL2 หรือ Linux + NVIDIA เมื่อเปิด `"GPU": true` | `make docker-up` | Compose รันแบบ detached ดูด้วย `make docker-stat` แล้วออกด้วย Ctrl+P ตามด้วย Ctrl+Q |
| Mac ที่รองรับ Metal | `make solo GPU=true` | เมื่อมี tmux ให้กด Ctrl+B ตามด้วย D เพื่อปล่อยให้ขุดต่อ |
| Mac ที่เปิดโหนด native ไว้อยู่แล้ว | `make background GPU=true` | miner แยกจาก terminal และเขียนผลลง log |

บน Mac ที่ใช้ Compose อยู่ ให้รัน `make docker-down` และรอให้โหนดปิดก่อนเปลี่ยนไปใช้ `make solo GPU=true` กับ datadir เดิม ส่วน Windows ใช้ Docker Desktop แบบ WSL2 และไดรเวอร์ NVIDIA สำหรับ Windows ที่รองรับ CUDA ใน WSL ตัว miner มี kernel สำหรับ Pascal (sm_61) มาด้วย การรันด้วย Docker ใช้ไดรเวอร์จากเครื่องโดยตรง [NVIDIA CUDA on WSL](https://docs.nvidia.com/cuda/archive/12.8.1/wsl-user-guide/index.html) · [Docker Desktop GPU](https://docs.docker.com/desktop/features/gpu/)

สำหรับเครื่องที่ใช้ทำงานด้วย ให้เริ่มจากค่าด้านล่างใน `datadir/miner.json` โดยเก็บค่า CPU เดิมไว้ได้

```json
{
  "CORES": 1,
  "CPU_PERCENT": 25,
  "GPU": true,
  "GPU_BATCH_SIZE": 4096,
  "GPU_PERCENT": 10
}
```

- `GPU_BATCH_SIZE` กำหนดจำนวน nonce ต่อชุด (1–262144) โดยหนึ่ง GPU thread ลองหนึ่ง nonce ตัว GPU จัดตารางงานลงคอร์จริงเอง ชุดเล็กช่วยให้คืนคิวได้เร็ว ชื่อเดิม `GPU_THREADS` และ `--gpu-threads` ยังใช้ได้ หากแก้ JSON ให้ใช้เพียงชื่อเดียว
- `GPU_PERCENT` กำหนดสัดส่วนเวลาส่งงานเฉลี่ย (1–100) เช่นที่ 10% ถ้าส่งงานและรอผลใช้เวลา 1 ms โปรแกรมจะพักประมาณ 9 ms ก่อนส่งชุดถัดไป ระหว่างชุด GPU อาจใช้งานสูงชั่วคราว ตัวเลข utilization ที่ระบบแสดงจึงอาจต่างจากค่านี้
- ค่าเริ่มต้นคือปิด GPU เมื่อเปิดใช้จะเริ่มที่ 4,096 nonce ต่อชุด และ 10% ถ้าแอปที่ใช้กราฟิกยังกระตุก ลอง `GPU_PERCENT=5 GPU_BATCH_SIZE=1024` กับคำสั่งเปิด miner ใหม่ ค่าที่ระบุตอนรันมีสิทธิ์ก่อนค่าในไฟล์ ส่วน tmux ที่รันอยู่ต้องหยุด miner เดิมก่อนเปิดใหม่
- เมื่อเปิด GPU โปรแกรมจะตรวจผล hash ของบล็อก genesis กับการ์ดที่เลือกก่อนเริ่ม หาก GPU ทำงานผิดพลาดจะบันทึก `GPU OFF` และ CPU ที่รันอยู่จะขุดต่อ บน Windows และ Linux เมื่อเปิด GPU `make docker-up` จะลองเปิด container ทดสอบที่ขอ NVIDIA GPU ก่อน ถ้า Docker ให้ GPU ไม่ได้ เช่น เครื่องไม่มีการ์ด NVIDIA หรือยังไม่มีไดรเวอร์ที่รองรับ WSL2 ระบบจะแสดงสาเหตุแล้วเริ่ม miner ด้วย CPU อย่างเดียว หลังติดตั้งไดรเวอร์ให้รัน `make docker-up` อีกครั้ง หรือตั้ง `"GPU": false` เพื่อข้ามการทดสอบ

ไบนารีรองรับ `--gpu`, `--gpu-batch-size` และ `--gpu-percent` สำหรับทดสอบบนเครื่องที่มี GPU รัน `cargo test --locked gpu_matches_cpu_across_nonce_ranges -- --ignored` หากแก้ไฟล์ kernel ให้สร้าง PTX สำหรับ NVIDIA ใหม่ด้วย `sh scripts/build-ptx.sh` โดยใช้ Clang ที่รองรับ NVPTX (กำหนด `CLANG` ได้)

## เชื่อมต่อโหนด

ค่าปริยายคือ RPC บน loopback ตามพอร์ตของ `--network` ซึ่งเลือกได้จาก `mainnet`, `testnet` (testnet3), `testnet4` และ `regtest` โปรแกรมตรวจเครือข่ายของโหนดก่อนเริ่มขุด อ่านไฟล์ `.cookie` จาก data directory มาตรฐานของเครือข่ายนั้น และอ่านใหม่ทุกคำขอเพื่อรองรับการรีสตาร์ตโหนด

ระบุ `--rpc-url` และ `--cookie` เมื่อโหนดใช้พอร์ตหรือตำแหน่งข้อมูลอื่น หากใช้ RPC แบบ username/password ให้ตั้งตัวแปรสภาพแวดล้อม `BTC_RPC_USER` และ `BTC_RPC_PASSWORD` การระบุ `--cookie` โดยตรงมีลำดับก่อนสองตัวแปรนี้ ใช้ loopback หรือช่องทางเข้ารหัสเมื่อส่งข้อมูลรับรอง

CLI ขอ template ใหม่ทุก 5 วินาที ปรับได้ด้วย `--refresh-secs` เมื่อ RPC ขาดการเชื่อมต่อ โปรแกรมพักการขุดและลองใหม่โดยเพิ่มระยะรอจนถึง 30 วินาที หากส่งบล็อกแล้วการเชื่อมต่อขาด โปรแกรมเก็บบล็อกนั้นไว้ในหน่วยความจำเพื่อลองส่งอีกครั้ง

## ทดลองบน regtest

ตัวอย่างสำหรับเครื่องที่ติดตั้ง `bitcoind` และ `bitcoin-cli` ใช้โหนด regtest และกระเป๋าชื่อ `mining-demo` หากมีกระเป๋านี้โหลดอยู่แล้ว ข้ามบรรทัด `createwallet` ได้

```sh
bitcoind -regtest -daemonwait
bitcoin-cli -regtest createwallet mining-demo
BTC_ADDRESS=$(bitcoin-cli -regtest -rpcwallet=mining-demo getnewaddress)
./target/release/btc-mining-lite --network regtest --address "$BTC_ADDRESS"
```

เมื่อ log แสดง `ACCEPT` ให้กด Ctrl+C แล้วดูบล็อกล่าสุดด้วย `bitcoin-cli -regtest getbestblockhash` ดูตัวเลือกทั้งหมดด้วย `./target/release/btc-mining-lite --help`
