# Regenerate the multi-resolution application icon and WiX artwork with PowerShell 7 on Windows.
using namespace System.Drawing
using namespace System.Drawing.Drawing2D
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing.Common
function New-RoundedTile([int]$x,[int]$y,$w,$h,$radius,$top,$bottom,$edge,$stroke) {
    $p=[GraphicsPath]::new()
    $d=2*$radius
    $p.AddArc($x,$y,$d,$d,180,90)
    $p.AddArc(($x+$w-$d),$y,$d,$d,270,90)
    $p.AddArc(($x+$w-$d),($y+$h-$d),$d,$d,0,90)
    $p.AddArc($x,($y+$h-$d),$d,$d,90,90)
    $p.CloseFigure()
    $b=[LinearGradientBrush]::new([Rectangle]::new($x,$y,$w,$h),[ColorTranslator]::FromHtml($top),[ColorTranslator]::FromHtml($bottom),75.0)
    $pen=[Pen]::new([ColorTranslator]::FromHtml($edge),$stroke)
    $g.FillPath($b,$p)
    $g.DrawPath($pen,$p)
    $pen.Dispose();$b.Dispose();$p.Dispose()
}
$master=[Bitmap]::new(1024,1024)
$g=[Graphics]::FromImage($master)
$g.SmoothingMode='AntiAlias'
$g.ScaleTransform(4,4)
New-RoundedTile 9 12 238 236 56 '#414c52' '#05090b' '#182025' 3
New-RoundedTile 9 7 238 234 56 '#415056' '#10171c' '#657175' 2
$save=$g.Save()
$g.TranslateTransform(128,127)
$g.RotateTransform(-16)
New-RoundedTile -67 -77 116 137 19 '#efefed' '#718188' '#ffffff' 2
$g.Restore($save)
$save=$g.Save()
$g.TranslateTransform(128,124)
$g.RotateTransform(11)
New-RoundedTile -38 -80 113 136 18 '#9fffe8' '#009c8e' '#c2fff2' 2
$g.Restore($save)
New-RoundedTile 34 149 188 63 22 '#152327' '#020508' '#11181b' 3
New-RoundedTile 34 143 188 62 20 '#607379' '#202d33' '#87999c' 2
New-RoundedTile 101 174 54 8 4 '#c6fff2' '#6ef5d4' '#a7ffe8' 1
$g.Dispose()
function New-IconBitmap($n) {
    $im=[Bitmap]::new($n,$n)
    $gr=[Graphics]::FromImage($im)
    $gr.InterpolationMode='HighQualityBicubic'
    $gr.PixelOffsetMode='HighQuality'
    $gr.DrawImage($master,0,0,$n,$n)
    $gr.Dispose()
    return $im
}
$frames=@(16,20,24,32,40,48,64,96,128,256)
$writer=[IO.BinaryWriter]::new([IO.File]::Create("$PSScriptRoot/DropDock.ico"))
$writer.Write([uint16]0);$writer.Write([uint16]1);$writer.Write([uint16]$frames.Count)
$offset=6+16*$frames.Count
$streams=foreach($n in $frames){
    $frame=New-IconBitmap $n
    $ms=[IO.MemoryStream]::new()
    $frame.Save($ms,[Imaging.ImageFormat]::Png)
    if($n -eq 256){$frame.Save("$PSScriptRoot/../ui/icon.png",[Imaging.ImageFormat]::Png)}
    $frame.Dispose()
    $writer.Write([byte]($n%256));$writer.Write([byte]($n%256))
    $writer.Write([uint16]0);$writer.Write([uint16]1);$writer.Write([uint16]32)
    $writer.Write([uint32]$ms.Length);$writer.Write([uint32]$offset)
    $offset+=$ms.Length
    ,$ms
}
foreach($ms in $streams){$writer.Write($ms.ToArray());$ms.Dispose()}
$writer.Dispose()
foreach($a in @(@(493,58,438,6,46,'banner'),@(493,312,30,81,105,'dialog'))){
    $im=[Bitmap]::new($a[0],$a[1],[Imaging.PixelFormat]::Format24bppRgb)
    $gr=[Graphics]::FromImage($im)
    $gr.Clear([Color]::White)
    if($a[5] -eq 'dialog'){
        $bg=[LinearGradientBrush]::new([Rectangle]::new(0,0,164,312),[ColorTranslator]::FromHtml('#283b40'),[ColorTranslator]::FromHtml('#0c1216'),80.0)
        $gr.FillRectangle($bg,0,0,164,312)
        $bg.Dispose()
        $font=[Font]::new('Segoe UI',17,[FontStyle]::Bold,[GraphicsUnit]::Pixel)
        $gr.DrawString('DropDock',$font,[Brushes]::White,39,194)
        $font.Dispose()
    }
    $ico=New-IconBitmap $a[4]
    $gr.DrawImageUnscaled($ico,$a[2],$a[3])
    $ico.Dispose();$gr.Dispose()
    $im.Save("$PSScriptRoot/$($a[5]).bmp",[Imaging.ImageFormat]::Bmp)
    $im.Dispose()
}
$master.Dispose()
