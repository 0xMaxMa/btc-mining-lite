#!/bin/sh
set -eu
case "$BITCOIN_CHAIN" in
    main) network=mainnet; port=8332; cookie=/data/node/.cookie ;;
    test) network=testnet; port=18332; cookie=/data/node/testnet3/.cookie ;;
    testnet4) network=testnet4; port=48332; cookie=/data/node/testnet4/.cookie ;;
    regtest) network=regtest; port=18443; cookie=/data/node/regtest/.cookie ;;
    *) echo "Unsupported Bitcoin chain: $BITCOIN_CHAIN" >&2; exit 1 ;;
esac
init-miner-config /data
wallet="/data/wallet-$network.txt"
address=${BTC_ADDRESS:-}
if [ -z "$address" ]; then
    if [ ! -e "$wallet" ]; then
        btc-mining-lite create-wallet --network "$network" --output "$wallet"
    fi
    address=$(awk -F= '$1 == "address" {print $2; exit}' "$wallet")
fi
exec btc-mining-lite --network "$network" --address "$address" --rpc-url "http://node:$port" --cookie "$cookie" \
    --config /data/miner.json --log-file "/data/miner-$network.log"
