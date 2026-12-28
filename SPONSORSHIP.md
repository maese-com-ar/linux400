# Sponsor the Waimanu Linux® distribution

You can support Andrés Castiglia's work on Waimanu through
[GitHub Sponsors](https://github.com/sponsors/andrescastiglia) or
[Patreon](https://patreon.maese.com.ar). Contributions will help buy a server
and persistent memory for the SLS and DAX research lab. Either configuration
below would give us a starting point for the prototype.

## What we want to build

With **single-level storage (SLS)**, a program would refer to an object
by a stable identifier. The runtime would locate its data in a single logical
address space and manage placement across memory and storage. After a
restart, a program could reopen the same object even if its physical
location had changed.

[Linux Direct Access (DAX)](https://docs.kernel.org/filesystems/dax.html)
would let us map files on persistent memory directly into a process,
bypassing the page cache. We still need to design how writes become
durable and how interrupted updates are recovered. This is research for
a future version of the distribution.

## Hardware that would help

| Example server | Modules and supporting hardware |
| --- | --- |
| [Dell PowerEdge R750](https://www.servershop.in/product-page/dell-2u-rack-model-poweredge-r750-5318y-new-server) with [Xeon Gold 5318Y](https://www.intel.com/content/www/us/en/products/sku/215271/intel-xeon-gold-5318y-processor-36m-cache-2-10-ghz/specifications.html) | Dell-qualified Intel Optane Persistent Memory 200 Series modules, starting at 128 GB, with compatible DDR4 ECC RDIMMs. Configure **App Direct** to expose persistent capacity. |
| [HPE ProLiant DL380 Gen10](https://www.router-switch.com/p06420-b21.html) with Xeon Silver 4110 | Two 16 GB HPE DDR4 NVDIMM-N modules (kit 845264-B21) for **32 GB total**, compatible RDIMMs and a healthy HPE Smart Storage Battery with the correct cable. The battery powers the transfer from DRAM to flash during a power failure. |

The listings identify example servers. Confirm the installed modules,
firmware, slot layout and backup power with the seller before purchase.
See the [Dell memory specifications](https://www.dell.com/support/manuals/en-uk/poweredge-r750/per750_ts_pub_ism/memory-specifications?guid=guid-14a3602d-0dd7-4d96-ae71-e30733e1aefd&lang=en-us),
[HPE QuickSpecs](https://www.hpe.com/psnow/downloadDoc/HPE%20ProLiant%20DL380%20Gen10%20Server%20QuickSpecs-a00008180enw.pdf?id=a00008180enw.pdf)
and [HPE battery requirements](https://support.hpe.com/hpesc/public/docDisplay?docId=a00039342en_us&page=GUID-2F306F2C-4805-405F-890D-C83553870A51.html).

Our first test would write and commit an object, interrupt power during
the next update, then verify its contents and access permissions after
restart. A separate SSD would hold the operating system and a reference copy for comparison.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
