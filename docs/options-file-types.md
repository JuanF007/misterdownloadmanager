# Options: File types

[← Back to Options](options.md)

The **File types** page of **Options** decides which downloads the browser hands to MDM, and which it keeps: by the file's type, by the site, by the address and by the size. The same list of types decides which copied links MDM offers to download ([General](options-general.md#clipboard)). Open **Downloads → Options** and click the **File types** tab.

![Options on its File types page: the file types the browser hands to MDM and the sites it leaves alone](images/help/options-file-types.webp)
*File types: what the browser hands over, and the sites left alone.*

## Which file types MDM takes from the browser {#file-types}

**Automatically start downloading the following file types** is the list of file extensions the browser hands over, separated by spaces. `*` matches any characters, as in `R0*` (`R00`, `R01`...). **Default** puts the original list back.

The list starts with the usual archives, programs and installers (Windows, macOS and Linux ones: DMG, PKG, DEB, RPM, APPIMAGE, MSIX), music and videos, PDF and Office files, AI models and datasets (GGUF, SAFETENSORS, CKPT, PT, ONNX, PARQUET), 3D and CAD files (GLB, FBX, OBJ, STL, BLEND, STEP), design and camera RAW files, ebooks, disk images and split archives. Pages, scripts, plain text and web images are left out on purpose, so saving a picture or a page stays with the browser. A list you never changed gains the types a new version adds; one you edited stays as it is.

To make MDM take a type it leaves to the browser:

1. Click at the end of the list.
2. Type a space and the extension without its dot, such as `JSON`.
3. Click **OK**.

To make MDM take every file that has an extension, put a single `*` in the box. To leave a type to the browser, delete it from the list.

![Options, File types: the list of file types MDM takes from the browser, and its Default button](images/help/types-list.webp)
*Add a type at the end of the list, separated by a space; Default puts the original back.*

## Keep a site's downloads in the browser {#excluded-sites}

**Don't start downloading automatically from the following sites** lists sites whose downloads stay in the browser, separated by spaces. A name covers the site's subdomains too (`example.com` covers `www.example.com` and `dl.example.com`, as does `*.example.com`), `*` matches anything (`*.example.*`), and the files its pages link to on another server (a download server or a CDN) count as the site's, told by the page the download came from. A download with no page known is matched by its own address. **Default** puts the original list back.

Add a site here when its downloads need the browser itself, such as a bank's statements or a site that checks the browser before every file.

## Keep some addresses in the browser {#excluded-addresses}

**Don't start downloading automatically from the following addresses → Edit list ...** opens **Addresses left to the browser**: whole addresses, or parts of a site, one per line; `*` stands for any text, as in `example.com/private/*`. Use it when only part of a site should stay with the browser.

## Leave small files to the browser {#minimum-size}

**Don't take files smaller than (KB, 0 = any size)** leaves files under that size to the browser: a receipt, an icon, a small PDF you only want to look at. 0, the default, takes every size. A download whose size the server doesn't say is taken.

![Options, File types: Edit list for the addresses left to the browser, and the smallest size MDM takes](images/help/types-small.webp)
*Edit list ... for whole addresses; the box below for the smallest file MDM takes.*

## When a download still stays in the browser

The browser hands a download over only when all of these hold: **Use advanced browser integration** is on ([General](options-general.md#advanced-integration)), the browser is ticked there, the file's type is on this page's list, its site and address aren't excluded, and it isn't smaller than the size above. [The browser and MDM aren't connected](browser-help.md) goes through the rest, and the key chosen under **Keys** (Alt by default) while clicking keeps any one download in the browser ([Keys](options-general.md#keys)).

## Next

- [Options: Save to →](options-save-to.md)
- [All the Options pages](options.md)
