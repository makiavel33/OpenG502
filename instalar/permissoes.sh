#!/bin/sh
# Parte do instalador que precisa de sudo: acesso ao mouse e ao teclado virtual.
set -e
install -m644 "$(dirname "$0")/70-macro-mouse.rules" /etc/udev/rules.d/70-macro-mouse.rules
echo uinput >/etc/modules-load.d/macro-mouse.conf
modprobe uinput
udevadm control --reload
udevadm trigger --subsystem-match=misc --subsystem-match=hidraw --subsystem-match=input
udevadm settle
