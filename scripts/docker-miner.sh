#!/bin/sh
set -eu
case "$BITCOIN_CHAIN" in
    main) network=mainnet; cookie=/data/node/.cookie ;;
    test) network=testnet; cookie=/data/node/testnet3/.cookie ;;
    testnet4|regtest) network=$BITCOIN_CHAIN; cookie=/data/node/$network/.cookie ;;
    *) echo "Unsupported Bitcoin chain: $BITCOIN_CHAIN" >&2; exit 1 ;;
esac
wallet="/data/wallet-$network.txt"
address=${BTC_ADDRESS:-}
if [ -z "$address" ]; then
    if [ ! -e "$wallet" ]; then
        btc-mining-lite create-wallet --network "$network" --output "$wallet"
    fi
    address=$(awk -F= '$1 == "address" {print $2; exit}' "$wallet")
fi
exec btc-mining-lite --network "$network" --address "$address" --cookie "$cookie" \
    --cores "$CORES" --cpu-percent "$CPU_PERCENT" --log-file "/data/miner-$network.log"
