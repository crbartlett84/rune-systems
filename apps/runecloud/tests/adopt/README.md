# Trying the real provider against a pretend Azure

`azure.py` answers like Azure for one made-up resource group. It refuses every write, and prints `WRITE` if something tries.
With it, the code that RuneCloud writes for things that aren't in Terraform is tested with the real azurerm provider, without
an Azure subscription. It isn't part of the usual tests, because it downloads the provider.

1. Make a certificate for `localhost` and the names below as `c.pem` and `k.pem`, next to where you run it. Put your system's
   certificates and `c.pem` together in `ca.pem`.
2. Point `kv-contoso.vault.localhost` and `saapp.{blob,file,queue,table,dfs}.localhost` at 127.0.0.1 in your hosts file.
3. `python3 azure.py things.json` writes what's in it. `python3 azure.py` then runs it on port 8443.
4. Set `SSL_CERT_FILE=ca.pem`, `ARM_METADATA_HOSTNAME=localhost:8443`, `ARM_SUBSCRIPTION_ID=11111111-1111-1111-1111-111111111111`,
   `ARM_TENANT_ID` and `ARM_CLIENT_ID` to `22222222-2222-2222-2222-222222222222`, `ARM_CLIENT_SECRET=x` and `ADOPT_THINGS=things.json`.
5. `cargo test -p runecloud --lib against_the_real -- --ignored --nocapture`. `ADOPT_VERSION=3.117.1` tries an older provider, and
   `ADOPT_ONLY=saapp` one thing.
