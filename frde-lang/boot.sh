#!/bin/sh
# Starts the kernel that frde-lang made in a machine of its own for some seconds, and shows what it says.
cd "$(dirname "$0")"; D=target/run/vm; mkdir -p $D/esp/EFI/BOOT; cp ${EFI:-target/run/kernel.efi} $D/esp/EFI/BOOT/BOOTX64.EFI
[ -f $D/vars.fd ] || cp /usr/share/OVMF/OVMF_VARS_4M.fd $D/vars.fd
[ -n "$FRESH" ] && rm -f $D/disk.img; [ -f $D/disk.img ] || truncate -s 64M $D/disk.img
rm -f $D/qmp
timeout ${S:-15} qemu-system-x86_64 -m 512 -vga none -device VGA -machine q35,kernel-irqchip=split -enable-kvm -cpu host \
 -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd -drive if=pflash,format=raw,file=$D/vars.fd \
 -drive if=none,id=esp,format=raw,file=fat:rw:$D/esp -device ide-hd,drive=esp,bootindex=0 \
 -drive if=none,id=data,format=raw,cache=writeback,file=$D/disk.img -device virtio-blk-pci,drive=data \
 -display none -serial stdio -netdev user,id=net -device virtio-net-pci,netdev=net -qmp unix:$D/qmp,server=on,wait=off $Q </dev/null > $D/out 2>&1
sed 's/\x1b\[[0-9;?=]*[A-Za-z]//g' $D/out | tr -d '\r' | grep -v '^$' | tail -${N:-40}
