$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore
function Brush($a,$b,$angle=50){
 [Windows.Media.LinearGradientBrush]::new([Windows.Media.ColorConverter]::ConvertFromString($a),[Windows.Media.ColorConverter]::ConvertFromString($b),[double]$angle)
}
function Shape($fill,$path){$dc.DrawGeometry($fill,$null,[Windows.Media.Geometry]::Parse($path))}
$sizes=16,20,24,32,40,48,64,96,128,256
$mem=[IO.MemoryStream]::new()
$w=[IO.BinaryWriter]::new($mem)
$w.Write([uint16]0);$w.Write([uint16]1);$w.Write([uint16]($sizes.Count-1))
$offset=6+16*($sizes.Count-1)
foreach($n in $sizes){
 $visual=[Windows.Media.DrawingVisual]::new()
 $dc=$visual.RenderOpen()
 $dc.PushTransform([Windows.Media.ScaleTransform]::new($n/128,$n/128))
 if($n -ne 96){
 $dc.DrawRoundedRectangle((Brush '#26E3F8' '#4331CA'),$null,[Windows.Rect]::new(4,4,120,120),30,30)
 Shape (Brush '#33EDFF' '#0878F6' 80) 'M4 86 L4 34 Q4 4 34 4 H94 Q124 4 124 34 V42 C71 43 63 102 4 86Z'
 Shape (Brush '#085FEE' '#9265F9') 'M6 105 C58 118 68 54 124 55 V94 Q124 124 94 124 H34 Q14 124 6 105Z'
 if($n -ge 24){
 Shape (Brush '#F0FFFF' '#8EE6FF') 'M22 51 V34 Q22 22 34 22 H51 V29 H35 Q29 29 29 35 V51 Z M77 106 V99 H93 Q99 99 99 93 V77 H106 V94 Q106 106 94 106Z'
 }else{$dc.PushTransform([Windows.Media.ScaleTransform]::new(1.38,1.38,64,64))}
 }else{$dc.PushTransform([Windows.Media.ScaleTransform]::new(1.82,1.82,66,68))}
 $pointer='M38 43 Q36 36 43 38 L94 59 Q100 62 93 66 L75 71 L91 87 Q94 90 91 93 L87 97 Q84 100 81 97 L65 80 L58 95 Q55 100 52 94 Z'
 $dc.PushTransform([Windows.Media.TranslateTransform]::new(0,4))
 Shape (Brush '#714434A7' '#80211C84') $pointer
 $dc.Pop()
 Shape (Brush '#FFFFFF' '#C8F6FF') $pointer
 Shape (Brush '#FFFFFF' '#E8F8FF') 'M39 39 L73 71 L93 65 Q99 62 94 59 L43 38 Q40 37 39 39Z'
 $dc.Close()
 $bitmap=[Windows.Media.Imaging.RenderTargetBitmap]::new($n,$n,96,96,[Windows.Media.PixelFormats]::Pbgra32)
 $bitmap.Render($visual)
 $png=[Windows.Media.Imaging.PngBitmapEncoder]::new()
 $png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
 $stream=[IO.MemoryStream]::new();$png.Save($stream);$bytes=$stream.ToArray()
 if($n -eq 96){[IO.File]::WriteAllBytes("$PSScriptRoot/../assets/pointer.png",$bytes);continue}
 if($n -eq 128){[IO.File]::WriteAllBytes("$PSScriptRoot/../assets/mark.png",$bytes)}

 $w.Write([byte]($n%256));$w.Write([byte]($n%256));$w.Write([uint16]0);$w.Write([uint16]1);$w.Write([uint16]32)
 $w.Write([int]$bytes.Length);$w.Write([int]$offset)
 $pos=$mem.Position;$mem.Position=$offset;$w.Write($bytes);$offset=$mem.Position;$mem.Position=$pos
}
[IO.File]::WriteAllBytes("$PSScriptRoot/../assets/cursor.ico",$mem.ToArray())
