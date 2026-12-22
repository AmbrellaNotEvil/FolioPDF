$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$dialog=New-Object -ComObject WIA.CommonDialog
$device=$dialog.ShowSelectDevice(1,$false,$true)
$item=$device.Items.Item(1)
foreach($id in 6147,6148){$item.Properties.Item([string]$id).Value=[int]$env:FOLIO_DPI}
foreach($id in 6151,6152){$p=$item.Properties.Item([string]$id);$p.Value=$p.SubTypeMax}
$file=$dialog.ShowTransfer($item,'{B96B3CAB-0728-11D3-9D7B-0000F81EF32E}',$true)
$file.SaveFile($env:FOLIO_FILE)
