# Rasterize the app's vector mark for Win32 resources.
Add-Type -AssemblyName System.Drawing
$dir=New-Item -ItemType Directory -Force -Path "$PSScriptRoot\..\icons"
$bitmap=[Drawing.Bitmap]::new(256,256)
$g=[Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode='AntiAlias'
$g.ScaleTransform(256/108,256/108)
$p=[Drawing.Drawing2D.GraphicsPath]::new()
$p.AddArc(0,0,52,52,180,90)
$p.AddArc(56,0,52,52,270,90)
$p.AddArc(56,56,52,52,0,90)
$p.AddArc(0,56,52,52,90,90)
$p.CloseFigure()
function New-BoxBrush($color){ [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($color)) }
$g.FillPath((New-BoxBrush '#337bff'),$p)
function Add-BoxFace($c, $ps) {
 [Drawing.PointF[]]$points = for($i=0;$i -lt $ps.Length;$i+=2){ [Drawing.PointF]::new($ps[$i],$ps[($i+1)]) }
 $g.FillPolygon((New-BoxBrush $c),$points)
}
Add-BoxFace '#BEF1FF' @(22,35,54,17,86,35,54,52)
Add-BoxFace '#FFFFFF' @(21,40,51,57,51,91,21,74)
Add-BoxFace '#98CBFF' @(87,40,57,57,57,91,87,74)
$pen=[Drawing.Pen]::new((New-BoxBrush '#337bff'),3.6)
$pen.StartCap='Round'
$pen.EndCap='Round'
$g.DrawLine($pen,28,55,34,65)
$g.DrawLine($pen,34,65,28,68)
$g.DrawLine($pen,38,73,44,76)
$bitmap.Save("$dir\icon.png",[Drawing.Imaging.ImageFormat]::Png)
$png=[IO.File]::ReadAllBytes("$dir\icon.png")
$ico=[byte[]](0,0,1,0,1,0,0,0,0,0,1,0,32,0)+[BitConverter]::GetBytes([int]$png.Length)+[BitConverter]::GetBytes(22)+$png
[IO.File]::WriteAllBytes("$dir\icon.ico",$ico)
$tray=[Drawing.Bitmap]::new($bitmap,32,32)
[byte[]]$rgba=foreach($y in 0..31){foreach($x in 0..31){$c=$tray.GetPixel($x,$y);$c.R;$c.G;$c.B;$c.A}}
[IO.File]::WriteAllBytes("$dir\tray.rgba",$rgba)
$g.Dispose()
$bitmap.Dispose()
$tray.Dispose()
