$ErrorActionPreference='Stop'
$d=Split-Path -Parent $MyInvocation.MyCommand.Path
Add-Type -TypeDefinition @'
using System;using System.Runtime.InteropServices;
[ComImport,Guid("8BA5FB08-5195-40e2-AC58-0D989C3A0102"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IBlob{[PreserveSig]IntPtr GetBufferPointer();[PreserveSig]IntPtr GetBufferSize();}
public static class D{
[DllImport("d3dcompiler_47.dll",CharSet=CharSet.Ansi)]
public static extern int D3DCompile(byte[] src,IntPtr len,string name,IntPtr defs,IntPtr inc,string entry,string target,uint f1,uint f2,out IBlob code,out IBlob err);
public static byte[] Go(byte[] s,string e,string t){IBlob c,r;int h=D3DCompile(s,(IntPtr)s.Length,"shaders.hlsl",IntPtr.Zero,IntPtr.Zero,e,t,0x8000u,0,out c,out r);
if(h<0){string m="";if(r!=null)m=Marshal.PtrToStringAnsi(r.GetBufferPointer());throw new Exception(e+": "+m);}
byte[] b=new byte[(int)c.GetBufferSize()];Marshal.Copy(c.GetBufferPointer(),b,0,b.Length);return b;}}
'@
$src=[IO.File]::ReadAllBytes("$d\shaders.hlsl")
New-Item -ItemType Directory -Force "$d\cso"|Out-Null
foreach($m in 'quad','opaque_quad','shadow','path_tile','underline','monochrome_sprite','subpixel_sprite','polychrome_sprite'){
 foreach($s in @('vertex','vs'),@('fragment','ps')){
  $b=[D]::Go($src,"$($m)_$($s[0])","$($s[1])_4_1");[IO.File]::WriteAllBytes("$d\cso\$($m)_$($s[1]).cso",$b);"$m $($s[1]) $($b.Length)"}}
Compress-Archive "$d\cso\*" "$d\cso.zip" -Force
