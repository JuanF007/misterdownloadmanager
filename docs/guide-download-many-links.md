# How do I download many links at once?

[← Back to docs index](README.md)

Copy the links and choose **Tasks → Add batch download from clipboard** (**Ctrl+B**). MDM finds every link in what you copied and lists them in **Link grabber**: untick the ones you don't want, then click **Start** or **Add to queue**. The same window takes the links of a text file, of a web page, or a run of numbered files.

## Links you copied

For example: a list of episode links, one per line, or a forum post with links among its words.

1. Copy the links (select them and press **Ctrl+C**).
2. In MDM, choose **Tasks → Add batch download from clipboard**, or press **Ctrl+B**.
3. **Link grabber** lists each link once, ticked, in packages. Untick what you don't want (**Check all** and **Uncheck all** help) and choose each package's folder if you like.
4. Click **Start** to download them now, or **Add to queue** to download them later.

MDM reads the clipboard only when you choose the command. If what you copied holds no link, MDM says so. More in [Adding downloads](adding-downloads.md#from-the-clipboard).

## Links in a text file

1. Choose **Tasks → Import → From text file...** and pick the file.
2. **Link grabber** lists every web address in it. Untick what you don't want, then click **Add to queue**.

**Tasks → Import → From IDM export file...** reads an `.ef2` list the same way. See [A list of links](adding-downloads.md#a-list-of-links).

## Every link on a web page

With the [browser add-on](browser-integration.md), right-click the page and choose **Download all links with Mister Download Manager**. To take only some of them, select the part of the page that holds them, right-click the selection and choose **Download selected links with Mister Download Manager**. The links go to **Link grabber**, to tick there. A selection without a link works too, when addresses are written in it as text.

## Numbered files

For files that differ only by a number, such as `photo001.jpg` to `photo150.jpg`, choose **Tasks → Add batch download** and write the address with an asterisk where the number changes: `https://example.com/photo*.jpg`. See [Batch download](adding-downloads.md#batch-download-many-numbered-files).

## Where they go

Each file goes to its category's folder, or to the folder you chose for its package in **Link grabber**. See [How do I change where MDM saves downloads?](guide-change-download-folder.md)

## Next steps

- [Link grabber in detail →](link-grabber.md)
- [Download one file at a time →](guide-one-download-at-a-time.md)
- [All how-to guides →](how-to.md)
