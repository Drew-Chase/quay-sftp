export const SITE = "https://quayapp.com";

/** A page that search engines and shared links should know. Its path ends in a slash. */
export interface Page
{
    path: string;
    title: string;
    description: string;
}

export const HOME: Page = {
    path: "/",
    title: "Quay: an SFTP and FTP browser with a shell and an editor",
    description: "Browse, edit and move files on your servers over SFTP, FTP and FTPS, with a shell and a code editor "
        + "beside them. Free and open source, for Windows, macOS and Linux."
};

export const DOWNLOAD: Page = {
    path: "/download/",
    title: "Download Quay for Windows, macOS and Linux",
    description: "Get Quay, the free SFTP and FTP browser, for Windows, macOS and Linux on x86-64 and ARM64."
};

export const PAGES: Page[] = [HOME, DOWNLOAD];
