#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Assemble one trusted, local Linux plugin tree into a fresh API 1 ZIP."""
from pathlib import Path
import argparse, hashlib, os, re, shutil, subprocess, tempfile, tomllib, zipfile

def check(test, reason):
    if not test:
        raise ValueError(reason)

def checked_files(root):
    files=[]
    for f in sorted(root.rglob('*')):
        path=f.relative_to(root)
        check(not f.is_symlink(), f'Enlace no permitido {path}')
        check(len(path.as_posix())<=200 and all(re.fullmatch(r'[A-Za-z0-9._-]+',p) for p in path.parts),f'Ruta no válida {path}')
        check(f.is_dir() or f.is_file(),f'Archivo no regular {path}')
        if f.is_file() and '__pycache__' not in path.parts and f.suffix!='.pyc':
            files.append(path)
    check(len(files)<=4096 and sum((root/p).stat().st_size for p in files)<=512*1024**2,'Límite de ZIP excedido')
    return files

def inspect_elf(file, *flags):
    return subprocess.check_output(['readelf','-W',*flags,file],env=dict(os.environ,LC_ALL='C'),text=True)

def prepare(root):
    modules=root/'components'
    if not modules.exists(): return
    names=(modules/'required.txt').read_text().splitlines()
    check(sorted(names)==sorted(x.name for x in modules.iterdir() if x.is_dir()),'Revisa components/required.txt')
    note=(root/'NOTICE').read_text()+'\nPrivate programs for Linux x86-64\n'
    for name in names:
        check(re.fullmatch(r'[A-Za-z0-9_-]+',name),'Revisa el nombre del componente')
        mod=modules/name
        program=mod/'bin'/name
        version=(mod/'VERSION').read_text().strip()
        check(re.fullmatch(r'[A-Za-z0-9._+-]{1,65}',version),'Revisa VERSION')
        check(program.is_file() and 'X86-64' in inspect_elf(program,'-h'),'Falta el programa x86-64 '+name)
        program.chmod(0o755)
        note+=f'  {name} {version}\n'
        libs=[p for p in sorted((mod/'lib').glob('*')) if not p.name.endswith('.LICENSE')]
        needed=set(re.findall(r'Shared library: \[(.*?)\]',inspect_elf(program,'-d')))
        if not libs: continue
        for lib in libs:
            check(lib.is_file() and 'X86-64' in inspect_elf(lib,'-h'),f'Biblioteca no válida {lib.name}')
            check(lib.name in needed and f'Library soname: [{lib.name}]' in inspect_elf(lib,'-d'),f'Nombre o dependencia incompatible {lib.name}')
            lic=lib.with_name(lib.name+'.LICENSE')
            check(lic.is_file() and lic.stat().st_size,'Falta la licencia de '+lib.name)
            note+=f'  {lib.name} for {name}. See {lic.relative_to(root)}\n'
        # folders.py tries system libraries first. A RUNPATH would always prefer the private copy.
        if name=='personal4':
            check(not re.search(r'\((?:RUNPATH|RPATH)\)',inspect_elf(program,'-d')),'Unexpected FUSE search path')
            continue
        check(shutil.which('patchelf'),'Instala patchelf para asignar bibliotecas locales')
        current=subprocess.check_output(['patchelf','--print-rpath',program],text=True).strip()
        check(current in ('','$ORIGIN/../lib'),'El programa ya tiene rutas propias. Revísalas antes de cambiarlo.')
        subprocess.run(['patchelf','--set-rpath','$ORIGIN/../lib',program],check=True)
    (root/'NOTICE').write_text(note)

def with_usb(base, meta, product):
    check(meta['id']=='shared-cpu-v1','La opción USB requiere shared-cpu-v1')
    check(re.fullmatch('[0-9a-f]{4}:[0-9a-f]{4}',product),'Usa un solo modelo USB en formato abcd:0123')
    f=base/'plugin.toml'
    old=f.read_text()
    check(meta['capabilities']==['events','move-vcpus'] and 'usb_action' not in old,'Revisa los permisos USB')
    cfg=old.replace('capabilities = ["events", "move-vcpus"]','capabilities = ["events", "move-vcpus", "usb-devices"]')
    cfg=cfg.replace('No RAM resizing or USB device picker.','USB controls for '+product+'. No RAM resizing.')
    cfg+='''\n[[usb_devices]]
match = "'''+product+'''"
label = "Manual transfer"

[[setting]]
key = "usb_action"
kind = "choice"
label = "Physical USB '''+product+''' · Run once"
choices = ["Ready", "Status", "To Windows", "To Linux"]
default = "Ready"
'''
    check('usb-devices' in tomllib.loads(cfg)['capabilities'],'No se encontró la declaración de permisos')
    f.write_text(cfg)
    mod=Path(__file__).with_name('usb_control.py').read_text()
    (base/'bin/usb_control.py').write_text(mod.replace('VID:PID',product))
    with (base/'NOTICE').open('a') as out:
        out.write('Explicit USB transfer for '+product+'. Select To Linux before disabling or removing the plugin.\n')
    with (base/'README.md').open('a') as out:
        out.write('\nThis build adds USB controls for '+product+'. Choose To Linux before removal.\n')

def pack(tree, out, system=False, usb=None):
    tree=tree.resolve(strict=True)
    out=out.absolute()
    check(out.suffix=='.zip' and not out.resolve().is_relative_to(tree),'Genera un ZIP fuera de la carpeta de entrada')
    with tempfile.TemporaryDirectory() as d:
        base=Path(d)
        for rel in checked_files(tree):
            if system and rel.parts[0]=='components' and len(rel.parts)>3 and rel.parts[2]=='lib': continue
            dest=base/rel
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy(tree/rel,dest)
        meta=tomllib.loads((base/'plugin.toml').read_text())
        check(meta['api']==1 and re.fullmatch('[a-z][a-z0-9-]{1,39}',meta['id']),'Identidad de plugin inválida')
        check(meta['run']=='bin/host' and (base/'bin/host').is_file(),'Falta bin/host')
        (base/'bin/host').chmod(0o755)
        if usb: with_usb(base,meta,usb)
        prepare(base)
        files=checked_files(base)
        out.parent.mkdir(parents=True,exist_ok=True)
        with tempfile.TemporaryDirectory(dir=out.parent) as stage:
            tmp=Path(stage)/'package.zip'
            with zipfile.ZipFile(tmp,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
                for rel in files:
                    p=base/rel
                    info=zipfile.ZipInfo(meta['id']+'/'+rel.as_posix(),(2026,12,17,0,0,0))
                    info.create_system=3
                    info.external_attr=(0o100755 if p.stat().st_mode&0o111 else 0o100644)<<16
                    z.writestr(info,p.read_bytes(),compress_type=zipfile.ZIP_DEFLATED,compresslevel=9)
            os.link(tmp,out)  # never overwrite an existing ZIP
        print(hashlib.sha256(out.read_bytes()).hexdigest(),out.name)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('carpeta',type=Path)
    parser.add_argument('salida',type=Path)
    parser.add_argument('--sistema',action='store_true',help='Usar las bibliotecas del sistema, sin las copias privadas')
    parser.add_argument('--usb',metavar='VID:PID',help='Solo shared-cpu-v1. Añadir el control manual de un modelo USB físico')
    args=parser.parse_args()
    try: pack(args.carpeta,args.salida,args.sistema,args.usb)
    except (OSError,ValueError,subprocess.CalledProcessError) as error: parser.error(str(error))
