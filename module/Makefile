# Builds for the running kernel, or for another with KDIR=/usr/lib/modules/<version>/build
obj-m := ideapad_ec_fan.o
KDIR ?= /usr/lib/modules/$(shell uname -r)/build
# A kernel built with clang refuses modules built with gcc.
LLVM_FLAG := $(if $(shell grep -s CONFIG_CC_IS_CLANG=y $(KDIR)/.config),LLVM=1)

all:
	$(MAKE) -C $(KDIR) M=$(CURDIR) $(LLVM_FLAG) modules

clean:
	$(MAKE) -C $(KDIR) M=$(CURDIR) clean
