# text-service/ — TSF テキストサービス(Rust)

アプリのプロセスに読み込まれて、キー入力・変換の表示・候補ウィンドウを受け持つ
`OhageyTSF.dll` と、それを確かめる道具です(決定 0039)。

| 場所 | 中身 |
|---|---|
| `core/` | Windows に依存しない部分。ローマ字→かな、通信形式、キーの判定、合成バッファ、記号 |
| `client/` | エンジンとの通信、レジストリ、ログ |
| `dll/` | TSF の COM 実装と候補ウィンドウ。`guard.c` だけが C(決定 0017) |
| `tools/` | エンジンの検査と計測(`ohagey-tools`)、実際に打つ検査(`tip-mode/`)、アイコン作り |

## ビルドとテスト

`text-service/` の中で実行します。`.cargo/config.toml` と `rust-toolchain.toml` は
**カレントディレクトリから**探されるので、外から `--manifest-path` で呼ぶと、CRT が静的に
リンクされない DLL ができます。

```powershell
cargo build --locked --workspace --release
cargo test --locked --workspace
```

- `guard.c` のために MSVC(`cl.exe`)が要ります。無くても `cargo test -p ohagey-core` と
  `cargo clippy --target x86_64-pc-windows-msvc` は通ります
- `dll` のテストは候補ウィンドウを画面に出すので、使っている PC では CI に任せます

## 道具

エンジンを1つ指定して使います。道具が自分でエンジンを起動し、学習データは使い捨ての場所に
書きます。**おはぎーのエンジンが動いていると始まりません。**

```powershell
$env:OHAGEY_ENGINE_PATH = "C:\Program Files\Ohagey\OhageyEngine.exe"
```

| スクリプト(`tools/`) | 確かめること |
|---|---|
| `build-and-run.ps1` | エンジンと通信が噛み合うか |
| `build-and-run-context.ps1` | 左文脈が変換に届くか |
| `build-and-run-stability.ps1` | 同じ読みが同じ答えになるか |
| `build-and-run-latency.ps1` | 変換の速さ |
| `build-and-run-learning.ps1` | 確定すると何が変わるか(個人化なし・ありを続けて) |
| `build-and-run-personalization.ps1` | 確定した候補が上がるか、他の変換を壊さないか |
| `build-and-run-imported.ps1` | 取り込んだテキストが他の変換を壊さないか |
| `build-and-run-userdict.ps1` | 登録した語が出るか、他の変換を壊さないか |
| `sweep-personalization-alpha.ps1` | 個人化の強さごとの効果 |
| `check-backend-fallback.ps1` | 読み込めないバックエンドから CPU に戻るか |

## 変えるときに守ること

- **アプリを落とさない**(決定 0017)。COM メソッド・ウィンドウの手続き・DLL の入口は、
  すべて SEH と `catch_unwind` の両方で包む
- **COM を呼ぶ間、`RefCell` を借りたままにしない。** TSF は呼び出しの途中でこちらを
  呼び返す
- **パイプを `GENERIC_READ | GENERIC_WRITE` で開かない**(決定 0031)。
  `GENERIC_WRITE` は `FILE_CREATE_PIPE_INSTANCE` を含み、エンジンはそれをサンドボックスの
  アプリに許していない。メモ帳では動くのに、ストアアプリからは接続できなくなる
- **通信形式は手書き**(決定 0032)。`ohagey.proto` を変えたら `core/src/protocol.rs` も直す。
  エンジン側は生成コードなので、食い違いは `build-and-run.ps1` で分かる
- **読みと表示は別。** `henk` は「へんk」と表示し、エンジンには「へん」を送る
- **打った内容をログに書かない。** 長さと件数だけ

## 由来

Microsoft の SampleIME(MIT)を改造した C++ 版からの移植です。取り込み元は
[Windows-classic-samples](https://github.com/microsoft/Windows-classic-samples) の
`77f217b3f89d4dac7864a62cc91ff7b569f26a50`。最後の C++ 版は、このリポジトリの
`53164ef` の `tsf/` にあります。
