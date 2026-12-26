# R-APPLETV：Apple TV 在 Linux 的播放路徑研究

- 任務：issue #1024，lead 決定 250、決定 254 補充 3 與補充 4。
- 日期：2026-12-27。
- 方式：只讀紀錄、本專案的程式與公開網頁。沒有播放，沒有登入，沒有使用登入狀態。
- 本文件不含 cookie、token、金鑰、license 與帳號的值。

**結論：有條件可行。** Linux 的 Chrome（Widevine L3）拿得到正片的 license，也播得出畫面。omniplay 現有的 HLS 與 `cbcs` 路徑可以沿用。開工前要補 1 次觀察，補上第 11 節 T1～T4 的欄位。

## 0. 來源與標記

| 簡稱 | 來源 | 內容 |
|---|---|---|
| OBS1 | `docs/qa/APPLETV-OBS1.md` | 沒有登入：頁面、預告片、選片 API |
| OBS2 | `docs/qa/APPLETV-OBS2.md` 第 1～7 節 | 已登入，US 網址：license 被拒 |
| OBS2B | `docs/qa/APPLETV-OBS2.md` 第 8 節 | 同 OBS2，非無頭的 Chrome |
| OBS3 | `docs/qa/APPLETV-OBS3.md` | 已登入，`/tw` 網址：拿到 license |
| AGENT | lead 決定 254 補充 3 與交接單 `lead-appletv-feasible.md` | 唯讀 agent 在使用者桌面的試播 |
| WEB-n | 第 13 節的公開網頁 | Apple 的說明與第三方資料 |

- **[不確定]**：紀錄沒有直接證明。後面寫對應的實測編號（T 編號，見第 11 節）。
- **[推論]**：由紀錄或程式推得，沒有實測。

## 1. 播放路徑

**結論：可行。加密的影片走決定 55 的第 1 種路徑，也就是 CDM 的 `DecryptAndDecodeFrame`。**

### 1.1 網頁用戶端的步驟

步驟來自 OBS2 第 2 節與 OBS3 第 2 節。

| 順序 | 動作 | 主機與路徑 |
|---|---|---|
| 1 | 取主清單 | `GET play-edge.itunes.apple.com/WebObjects/MZPlayLocal.woa/hls/subscription/playlist.m3u8` |
| 2 | 取子清單 | `GET play-edge.itunes.apple.com/WebObjects/MZPlayLocal.woa/hls/subscription/stream/playlist.m3u8` |
| 3 | 取服務憑證 | `GET play.itunes.apple.com/WebObjects/MZPlay.woa/wa/widevineCert` |
| 4 | 設定憑證，每個 key 開 1 個 session | EME 的 `setServerCertificate`、`createSession`、`generateRequest`（`cenc`） |
| 5 | 要 license，每個 key 送 1 個請求 | `POST play-edge.itunes.apple.com/WebObjects/MZPlayLocal.woa/wa/fpsRequest` |
| 6 | 裝 license | EME 的 `update` |
| 7 | 取分段 | `vod-ap-aoc.tv.apple.com`、`vod-fa-aoc.tv.apple.com` |

- 主清單的查詢參數名稱：`cc`、`svcId`、`a`、`isExternal`、`t`、`brandId`、`id`、`l`、`aec`、`webbrowser`、`vsgn`、`xapsub`、`drmUsed`。
- 子清單的查詢參數名稱：`cc`、`g`、`cdn`、`t`、`mainAssetAdamId`、`a`、`p`、`st`、`keyInfo`。
- **[不確定]** 主清單的網址從哪個回應的哪個欄位取得，紀錄沒有寫（T1）。

### 1.2 和 Netflix 的 Linux 路線比較

| 項目 | Netflix | Apple TV | 相同嗎 |
|---|---|---|---|
| 身分 | Linux 的 Chrome，未修改的 CDM，L3 | 同左 | 相同 |
| 影片解密 | `DecryptAndDecodeFrame` | 同左 | 相同 |
| 加密音訊 | CDM 的 `Decrypt`，再用 libav 解碼 | 音訊是否加密，紀錄沒有分開寫（T2）。加密時走同一條路 | 路徑相同 |
| 影片 codec | H.264 | H.264（`avc1`）。L3 不能用 `hvc1`、`dvh1` | 相同 |
| 請求的外層 | MSL（自訂的加密訊息） | HTTPS 加 JSON，沒有 MSL | 不同 |
| 清單 | manifest（JSON），每軌 1 個檔案 | HLS 主清單加子清單，分段是 fMP4 | 不同 |
| 加密模式 | `cenc` | `cbcs`（`METHOD=SAMPLE-AES`） | 不同 |
| license 的 session | 引擎只開 1 個 | 網頁開 2 個，每個 key 1 個 | 不同 |
| 釋放 | 有釋放的請求 | 沒有確認（第 3.4 節） | 不同 |

Apple TV 的清單格式最接近現有的 Disney+ 路線。`src/disney_play.rs` 用 `hls::open` 選軌，再把清單交給引擎。Apple TV 可以用同樣的結構。

### 1.3 預告片

- OBS1 看的 2 部預告片沒有加密訊號。這類內容可以用 libav 解碼（決定 54、決定 59 補充 3 與補充 4）。
- 每次播放仍要檢查清單與初始化分段。有 1 個加密訊號，就整部走 CDM。

## 2. CDM 對 `cbcs` 的支援

**結論：CDM 與引擎都已經能解 `cbcs`。要補的是多個 session 與服務憑證，不是解密。**

### 2.1 已經有的部分

| 項目 | 證據 |
|---|---|
| CDM 宣告支援 `cenc` 與 `cbcs` | `docs/disney/research.md` 第 3.2 節（CDM 4.10.3112.0，和 AGENT 用的 Chrome 相同） |
| 影片用 `cbcs` 送 `DecryptAndDecodeFrame` | `src/cdm.rs` 的 `decode` 與 `init_video_h264` |
| 讀 `schm`、`tenc` 的 pattern 與固定 IV | `src/mp4.rs` |
| `SAMPLE-AES` 加 Widevine 的 `KEYFORMAT` 判成 `cbcs` | `src/hls.rs` 的 `key_set_protection` |
| 實際播過公開的 `cbcs` 內容 | `docs/qa/D1-HLS.md`：Axinom 播 60 s，沒有 `DecryptAndDecodeFrame status` 錯誤 |

- 正片的子清單同時有 FairPlay、PlayReady、Widevine 的 `EXT-X-KEY`。`key_set_protection` 先找 Widevine，所以判定是 `cbcs`，不會判成不支援。
- **[不確定]** Apple TV 的分段沒有用 omniplay 解過（T5）。

### 2.2 要補的部分

1. **多個 session。** `Cdm` 只記 1 個 session id。第 2 次呼叫 `license_challenge` 會蓋掉第 1 個 id。之後 `update` 與 `close_session` 只作用在最後 1 個。
   - 每個 session 要有自己的 id。更新與關閉都要指定 session。
   - 所有 session 的 key 都要留到播放結束。
2. **每個 key 分開要 license。** `hls::open` 把所有 PSSH 接成 1 段。引擎用這 1 段呼叫 1 次 `LicenseProvider::license`。`fpsRequest` 還要每個 key 的 `uri`。Apple TV 的 `LicenseProvider` 要自己保存「PSSH、`uri`」的清單，逐一送請求。
3. **服務憑證。** `set_server_certificate` 只收 `SignedDrmCertificate`（第 1 個位元組是 `0x0a`）。`widevineCert` 的回應是 1510 bytes，網頁交給 EME 的是 705 bytes。**[不確定]** 中間的編碼或外層格式沒有紀錄（T2）。
4. **PSSH 的來源。** `Key::pssh` 把 `data:` 網址的 base64 內容直接當成 PSSH。網頁交給 `generateRequest` 的是 56 bytes 的 `cenc` 資料。**[不確定]** `data:` 的內容是完整的 PSSH，還是要由播放器組成（T2）。
5. **選軌的上限。** `hls::select` 選上限內最大的 `avc1`。主清單最大列到 3840×2160，所以一定要給上限（第 10 節）。

## 3. license（`fpsRequest`）

**結論：請求與回應的形狀已知，可以用現有的 CDM 產生與安裝。續約與釋放還沒有確認。**

### 3.1 請求

`POST`，內文是 JSON。Widevine 也用 `fpsRequest` 這個路徑。

| 欄位（在 `streaming-request` 下） | 型別 |
|---|---|
| `version` | 數字 |
| `streaming-keys[].id` | 數字，請求內的序號 |
| `streaming-keys[].lease-action` | 字串 |
| `streaming-keys[].challenge` | 字串，CDM 的 license 請求 |
| `streaming-keys[].uri` | 字串 |
| `streaming-keys[].key-system` | 字串 |
| `streaming-keys[].adamId` | 字串 |
| `streaming-keys[].isExternal` | 布林值 |
| `streaming-keys[].svcId` | 字串 |

header 名稱：`accept`、`authorization`、`content-type`、`referer`、`sec-ch-ua`、`sec-ch-ua-mobile`、`sec-ch-ua-platform`、`user-agent`、`x-apple-music-user-token`、`x-apple-renewal`。

### 3.2 回應

| 欄位（在 `streaming-response` 下） | 型別 |
|---|---|
| `version` | 數字 |
| `streaming-keys[].id` | 數字 |
| `streaming-keys[].status` | 數字。0 是成功，-1002 是拒絕 |
| `streaming-keys[].license` | 字串，成功時才有 |
| `streaming-keys[].renew-after` | 數字 |
| `streaming-keys[].encrypted-license` | 布林值 |
| `streaming-keys[].is-low-value` | 布林值 |

- OBS3 只寫出成功時的欄位名稱，沒有寫每個欄位的完整路徑。上表把它們放在 `streaming-keys[]` 下，這是 **[推論]**（T2）。
- 拒絕時 HTTP 狀態碼仍是 200。程式一定要讀每個 key 的 `status`。
- 有 1 個 key 不是 0，就停止播放。不改用其他路徑（決定 54）。

### 3.3 要的身分

- `x-apple-music-user-token`：**[推論]** 使用者的 token，登入後才有。
- `authorization`：**[推論]** 網頁用戶端的 token，和 MusicKit 的 developer token 同類。Apple Music API 的使用者請求也用 2 種 token（WEB-4）。取得的位置沒有紀錄（T1）。
- 只用網頁用戶端自己的 token 與公開協定。不用官方 App 的 token、端點身分或金鑰（決定 56）。

### 3.4 續約與釋放

| 項目 | 已知 | 還不知道 |
|---|---|---|
| 續約 | 回應有 `renew-after`，OBS3 的 2 個值是 10577、10641。請求有 `x-apple-renewal` header 與 `lease-action` | 單位、續約請求的內容、license 的到期時間（T3） |
| 釋放 | OBS3 停止後約 20 s 有第 3 個 `fpsRequest`，回應 144 bytes，不是 JSON。EME 有 2 次 `close()` | 這個請求是不是釋放（T3） |

- **[推論]** `renew-after` 的單位如果是秒，2 個值約是 2.9 小時。
- 引擎現在只在開始時要 1 次 license，沒有續約的介面。第 1 版可以不做續約。license 到期時，沿用現有的到期處理。
- 停止時先關閉所有 session。log 不可以把「關閉 session」寫成服務已確認釋放。釋放確認前要怎麼記錄，由 lead 決定（L2）。

### 3.5 `-1002` 的原因

- OBS2、OBS2B 用 US 的網址，全部是 `-1002`。OBS3 用 `/tw` 的網址，全部是 0。lead 判定最可能的原因是網址的區域和帳號不符。
- 區域可能不是唯一的原因。AGENT 登入後馬上播的 2 次也是 `-1002`，約 1.5 分鐘後是 0。這 2 次播的可能是自動預覽或另一部片。
- OBS3 播的片子和 OBS2 不同。所以「同 1 集只換區域就會成功」沒有直接證據。
- 錯誤訊息只寫「服務沒有發出播放授權」與代碼。不要寫成區域錯誤，也不要當成同時播放的上限。

## 4. 登入狀態

**結論：照決定 208 的做法可行。只保存播放需要的項目。**

1. 使用者執行登入指令。omniplay 用專用的設定檔開 Chrome，目錄是 `~/.config/omniplay/appletv/browser/`，權限 700。
2. 使用者在 Apple 的登入頁自己輸入帳密與雙重驗證碼。agent 不經手，也不看畫面。
3. omniplay 經 CDP 的 `Network.getCookies` 讀登入狀態，再關閉瀏覽器。
4. 登入狀態過期時，用同一個設定檔在背景更新 1 次。失敗才顯示登入失效畫面。

現有的 `src/login_browser.rs` 已經有開瀏覽器、設定檔鎖與方法的允許清單。Apple TV 要注意 2 點：

- `getCookies` 的網址只給 `https://tv.apple.com/`。**[推論]** 這個網址也可能帶出整個 Apple 帳號共用的 cookie。程式要用 cookie 名稱的允許清單，只保存播放需要的項目，丟掉其他項目。
- **[不確定]** 需要的 cookie 名稱、有效時間，以及 token 是否只存在 cookie，紀錄沒有寫（T1）。

`handoff/CREDENTIALS.md` 的位置表還沒有 Apple TV。lead 要先加 1 列，再開始登入的任務（L3）。

## 5. 同時播放的上限與租約

**結論：官方上限是 6 路，但本專案照舊同一時間只播 1 路。**

- Apple 的說明：大部分內容 1 個訂閱可以同時播 6 路，部分內容較少。Apple Music 學生方案附的 Apple TV 只能播 1 路。Apple TV 頻道大多是 3 路，各頻道不同（WEB-1）。
- **[不確定]** 超過上限時，`fpsRequest` 的 `status` 或畫面訊息是什麼，紀錄沒有看到。不要為了找這個代碼故意開多路播放。

租約的做法：

| 情況 | 用法 |
|---|---|
| 瀏覽器觀察 | `nflease.py grant` 與 `return`，加 `--service appletv` |
| omniplay 播放 | `nflease.py run --service appletv -- ...`，播完用 `return` |

`tools/nflease.py` 看 log 判斷狀態。播放器要印出下列文字：

| 時機 | log |
|---|---|
| 拿到 license | `[appletv] license <N> bytes` |
| 確認超過同時播放上限 | `[appletv] quota:` 加代碼 |
| 結束並釋放 | `license released` |

- 2 個 key 都成功後，才印 1 行 license。`<N>` 寫總位元組數。
- 不認得的 `status` 印一般的錯誤，不印 `quota:`。

## 6. 區域

**結論：清單與目錄的請求一律用帳號的區域。`cc` 與 `sf` 會跟著網址的區域段改變，但帳號區域的欄位還沒有觀察到。**

### 6.1 已經看到的對應

| 網址的區域段 | 主清單的 `cc` | `uts/v3` 的 `sf` | 正片的 license |
|---|---|---|---|
| `/us/` | US（決定 254 補充 3） | 143441 | `-1002`（OBS2） |
| `/tw` | TW | 143470 | 0（OBS3） |

- `cc` 是 2 個字母的國家代碼。`sf` 是商店的數字代碼。
- 網址的區域段可以由使用者或連結改變，所以它不是帳號區域的證明。

### 6.2 帳號區域從哪裡取得

依下列順序確認。確認前不寫死在程式裡。

| 順序 | 候選來源 | 已知 | 還要確認（T1） |
|---|---|---|---|
| 1 | `GET buy.tv.apple.com/account/web/infoRefresh` 的回應。同組還有 `/account/web/info` | 登入後播放時會送 `infoRefresh`（OBS2）。沒有登入時 `info` 回 401（OBS1），所以它和帳號有關 | 回應有沒有區域的欄位，與欄位的路徑 |
| 2 | `GET api.music.apple.com/v1/me/storefront` 的 `data[].id` | Apple 的公開文件說它回傳使用者的商店，`id` 是國家代碼（WEB-4） | 網頁版的 Apple TV 有沒有用它。紀錄沒有看到。沒看到就不採用 |
| 3 | 登入後開 `https://tv.apple.com/`，讀轉址後網址的區域段 | 網址有區域段 | 登入後會不會轉到帳號的區域 |

`sf` 的取得方式也要確認：由同一個回應取得，或由國家代碼查表。第 1 版不要自己寫死 1 張表。公開的路徑清單有 `/uts/v3/storefronts`（WEB-5），但紀錄沒有看到網頁使用它。

### 6.3 規則

1. 已登入：用帳號的區域產生網址的區域段、`cc` 與 `sf`。3 個值一定要是同一個區域。
2. 已登入但讀不到區域：停止播放，顯示錯誤。不要預設 US。
3. 使用者貼上其他區域的網址：只取片子的 id，改用帳號的區域。帳號的區域沒有這部片時，顯示「你的地區沒有這部影片」。
4. 沒有登入：用使用者貼上的網址的區域段。沒有網址時，用使用者設定的區域。2 個都沒有時，用服務首頁給的區域。這時只能看目錄與沒有加密的預告片。
5. 登入後，丟掉沒有登入時的區域與目錄快取。

OBS1 沒有登入時，商店區域是 US。所以沒有登入時的區域不能沿用到登入後。

## 7. 選片、詳細頁、搜尋、繼續觀看

**結論：首頁、節目、單集的 API 已知，而且不用登入。搜尋與繼續觀看還沒有觀察。**

| 功能 | API（`tv.apple.com` 下） | 狀態 |
|---|---|---|
| 首頁 | `/api/uts/v3/canvases/channels/tvs.sbd.4000` | OBS1 看到 |
| 頻道 | `/api/uts/v3/channels/tvs.sbd.4000` | OBS1 看到 |
| 節目 | `/api/uts/v3/shows/umc.cmc.<id>` | OBS1 看到 |
| 集數 | `/api/uts/v3/shows/umc.cmc.<id>/episodes` | OBS1 看到 |
| 單集 | `/api/uts/v3/episodes/umc.cmc.<id>` | OBS1 看到 |
| 播放資料 | `/api/uts/v3/contents/play-metadata/vod`、`/api/uts/v3/contents/umc.cmc.<id>/player-tabs` | OBS2 看到請求，沒有記回應 |
| 觀看狀態 | `POST /api/np/play/json` | OBS2 看到。**[推論]** 它更新觀看狀態 |
| 電影 | 公開清單有 `/uts/v3/movies/<id>` | 沒有觀察（T4） |
| 搜尋 | 公開清單有 `/uts/v3/search` | 沒有觀察（T4） |
| 繼續觀看 | 公開清單有 `/uts/v3/shelves/play-next`、`/uts/v3/play-history` 等 | 沒有觀察（T4） |

- 共同的查詢參數名稱：`caller`、`locale`、`pfm`、`sf`、`utscf`、`utsk`、`v`。首頁多了 `treatment`，集數多了 `includeSeasonSummary`。
- 公開清單（WEB-5）的主機是 `uts-api.itunes.apple.com`，不是網頁版的主機。只當成觀察的線索。實作只用網頁版實際送出的請求。
- 首頁、節目、集數、單集可以對應到 `src/service.rs` 的 `Source`。`ServiceId` 要加 Apple TV。
- 節目頁的大部分資料由伺服器放在網頁內。集數另外用 API 取得。
- OBS2 沒有播出畫面，服務仍記下觀看狀態。所以每次實測都可能改變帳號的「繼續觀看」。
- 字幕的格式與帳號的設定檔切換，紀錄都沒有寫（T4）。

## 8. 廣告

**結論：沒有找到 Apple TV 訂閱的廣告方案。**

- Apple 的服務主管 Eddy Cue 在 2025-11 說，沒有推出廣告方案的計畫（WEB-2）。2026-12-27 搜尋時，沒有找到已推出廣告方案的消息。
- 部分運動直播有廣告（WEB-3）。直播不在第 1 版的範圍。
- 之後看到廣告時，照決定 71 原樣播放。不跳過、不封鎖、不縮短。

## 9. 使用條款

這一節只列事實，由使用者判斷。台灣版的 Apple 媒體服務條款（WEB-6）寫了下列限制：

- 只可以用 Apple 的軟體存取服務。
- 不可以用軟體或自動化程序抓取、複製或分析服務的內容。
- 不可以竄改或規避安全防護技術。
- 在居住的國家或地區使用服務。
- 影片內容需要 HDCP 連線。omniplay 不宣稱 HDCP 等級，要不要求由 license 伺服器決定。

omniplay 不是 Apple 的軟體，所以第 1 項不允許使用 omniplay 存取服務。要不要接受這個風險，由使用者決定（U1）。本專案不規避 DRM，解密只由未修改的 CDM 執行。

## 10. 界線與解析度

1. 解析度照 L3 的結果。AGENT 看到的正片大小是 862×392、864×432、864×486。OBS3 是 864×486、862×360。
2. 第 1 版的選軌上限建議是 864×486。
   - **[不確定]** 這是短時間播放看到的大小，不是 license 規則的證明。每種解析度用哪個 key，紀錄沒有寫（T2）。
   - 之後的紀錄證明同一個 license 可以播更高的解析度時，再由 lead 調整。
3. 預告片沒有加密，AGENT 看到 1920×1080。它不能證明正片的上限。
4. Apple 的說明寫 Chrome 最高 1080p，列出的平台沒有 Linux（WEB-7，只讀到搜尋摘要）。不要用這個數字當 Linux 的目標。
5. 不宣稱較高的安全等級、HDCP 等級或裝置能力（決定 56、REQ-XPL-025）。
6. User-Agent 寫 Linux 的 Chrome。`sec-ch-ua-platform` 等 header 要和它一致。
7. 不使用影片的「只解密」路徑。CDM 或服務拒絕時，播放失敗。
8. log、文件與測試資料不寫 cookie、token、`challenge`、`license`、key 的值與網址的查詢值。

## 11. 開工前與開工後的實測

T1～T4 可以合成 1 次 qa 觀察。需要 lead 開瀏覽器與 `--service appletv` 的租約。只記欄位名稱、型別、長度與是否相同。

| 編號 | 前提 | 要確認的事 | 用在 |
|---|---|---|---|
| T1 | 已登入，不用播放正片 | 帳號區域的回應與欄位；登入需要的 cookie 名稱；2 種 token 的來源位置；主清單網址的來源欄位 | 登入、區域 |
| T2 | 播 1 部正片 30 s | `widevineCert` 的外層格式；`data:` 內容是不是 PSSH；每種解析度與音訊各用第幾個 key；`EXT-X-STREAM-INF` 有沒有 `HDCP-LEVEL` 或 `ALLOWED-CPC`；license 回應的欄位路徑 | 播放 |
| T3 | 和 T2 同 1 次 | `lease-action` 在開始與停止時是哪個動作名稱；`x-apple-renewal` 的用途；停止後的 `fpsRequest` 是不是釋放；`renew-after` 的單位 | 釋放、續約 |
| T4 | 已登入，不用播放正片 | 搜尋、電影、繼續觀看的 API；字幕的格式；設定檔的切換 | 目錄 |
| T5 | 播放任務完成 | omniplay 播 1 部正片，2 個 key 都可用，沒有解碼錯誤 | 驗收 |

## 12. 判定與建議

### 12.1 判定

| 項目 | 判定 | 條件 |
|---|---|---|
| 身分 | 可行 | Linux 的 Chrome 與 L3，不改身分 |
| 加密 | 可行 | 影片只走 `DecryptAndDecodeFrame`；T5 確認 |
| license | 有條件可行 | 加多個 session；T2 確認憑證與 PSSH |
| 續約與釋放 | 有條件可行 | T3 確認；第 1 版不續約 |
| 登入 | 有條件可行 | T1 確認 cookie 名稱與 token 的來源 |
| 區域 | 有條件可行 | T1 確認帳號區域的欄位 |
| 目錄 | 有條件可行 | 首頁與節目可行；T4 確認搜尋與繼續觀看 |
| 畫質 | 可行，約 SD | 照 L3 的結果 |
| **整體** | **有條件可行** | T1～T3 完成，而且使用者接受第 9 節的風險 |

### 12.2 建議的順序

1. qa 做 T1～T4 的觀察。
2. sa 寫 REQ-ATV-*。
3. 登入任務：專用的瀏覽器設定檔、帳號區域。
4. 第 1 個播放任務（第 12.3 節）。
5. 目錄、詳細頁、搜尋、繼續觀看，各開 1 個任務。

### 12.3 第 1 個播放任務的建議範圍

目標：用 1 個 Apple TV 網址播 1 部已訂閱的正片，有畫面、聲音、暫停、跳轉與正常結束。

| 檔案 | 改動 |
|---|---|
| `src/appletv_play.rs`（新檔） | 主清單、子清單、`fpsRequest`、`LicenseProvider`、區域檢查、log |
| `src/lib.rs` | 加 1 行 `pub mod` |
| `src/cdm.rs` | 多個 session：各自更新，結束時全部關閉 |
| `src/service.rs` 與比對 `ServiceId` 的檔案 | `ServiceId` 加 Apple TV |
| `play` 指令的程式 | `parse_target` 認得 `tv.apple.com` 的網址；`OMNIPLAY_PLAY_ONLY` 支援 `appletv` |
| `tools/hooks/display_guard.py` | 見下方 |
| `tools/hooks/test_display_guard.py` | 見下方 |

`display_guard.py` 的改動是**合併的必要條件**。現在的 hook 把 `https://tv.apple.com/...` 判成不需要租約。

1. `SERVICES` 加 `appletv`。
2. `SERVICE_DOMAIN` 加 `"appletv": "tv.apple.com"`。不要用 `apple.com`，範圍太大。
3. `LEASE_MSG` 加 `appletv`。`decide` 用服務名稱直接查這個表，少了這一項會發生 `KeyError`。
4. `play` 接受單獨的 `umc.cmc.<id>` 時，`target_services` 也要認得它。現在這種參數判成 `ANY`，任何租約都不能播。第 1 版可以只接受網址。
5. 測試至少有 5 種情況：
   - `https://tv.apple.com/...` 沒有租約時，hook 擋下。
   - 有 `appletv` 租約時，hook 放行。
   - 只有 `netflix` 或 `disney` 租約時，hook 擋下。
   - 沒有寫 `https://` 的 `tv.apple.com/...` 需要 `appletv` 租約。
   - `https://tv.apple.com.example.com/...` 照現有的規則要求租約，因為網址含有服務的網域。

不在這個任務內：目錄、搜尋、續約、直播、離線下載、商店租借與購買的片、其他平台。

建議的驗收條件：

- 2 個 key 的 `status` 都是 0，log 有 1 行 `[appletv] license <N> bytes`。
- log 有 `[video] path=cdm scheme=cbcs`，沒有 `DecryptAndDecodeFrame status`。
- 播 60 s，跳轉 2 次，結束碼 0。
- 結束後，log 有 `license released`，租約可以正常歸還。
- 帳號的區域和請求的 `cc`、`sf` 相同。讀不到帳號的區域時，不送 license 請求。
- log 沒有 token、cookie、key 與網址的查詢值。

`src/cdm.rs` 是所有服務共用的檔案。這個任務也要跑 Netflix 與 Disney+ 的回歸測試。lead 可以把多個 session 拆成前一個任務。

### 12.4 要決定的事項

| 編號 | 誰決定 | 事項 | 建議 |
|---|---|---|---|
| L1 | lead | 多個 session 要不要先拆成獨立的任務 | 拆。它用公開內容就能做回歸測試 |
| L2 | lead | T3 找不到釋放的請求時，關閉 session 算不算 `license released` | 參考 Disney+ 的現有做法，由 lead 寫明 |
| L3 | lead | `handoff/CREDENTIALS.md` 加 Apple TV 的位置 | 登入任務開工前加 |
| L4 | lead | 第 1 版的解析度上限 | 864×486 |
| U1 | 使用者 | 接不接受第 9 節的條款風險 | 開發前問 |

## 13. 公開來源

讀取日期都是 2026-12-27。

| 編號 | 網址 | 用在 |
|---|---|---|
| WEB-1 | <https://support.apple.com/en-au/118239> | 同時播放的上限 |
| WEB-2 | <https://www.hollywoodreporter.com/business/digital/apple-wbd-ad-tier-apple-tv-eddy-cue-1236421535/> | 廣告方案（搜尋摘要） |
| WEB-3 | <https://splashbaymedia.com/blog/does-apple-tv-have-ads/> | 運動直播的廣告（搜尋摘要，第三方） |
| WEB-4 | <https://developer.apple.com/documentation/applemusicapi/get-a-user's-storefront> | 使用者商店的 API（搜尋摘要） |
| WEB-5 | <https://gist.github.com/quacksire/6d42a9eaed6a216584b54b082061765c> | `uts/v3` 的路徑清單（第三方） |
| WEB-6 | <https://www.apple.com/legal/internet-services/itunes/tw/terms.html> | 使用條款 |
| WEB-7 | <https://support.apple.com/en-us/119599> | 瀏覽器的解析度（搜尋摘要） |
