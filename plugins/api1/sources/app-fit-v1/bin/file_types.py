"""Document and media formats shared by both desktop directions."""

TYPES = {
    "txt": "text/plain", "log": "text/x-log", "md": "text/markdown", "json": "application/json",
    "csv": "text/csv", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg",
    "bmp": "image/bmp", "tif": "image/tiff", "tiff": "image/tiff", "gif": "image/gif",
    "avif": "image/avif", "heic": "image/heif", "heif": "image/heif", "ico": "image/vnd.microsoft.icon",
    "jfif": "image/jpeg", "jpe": "image/jpeg", "jxl": "image/jxl",
    "pdf": "application/pdf", "html": "text/html", "htm": "text/html", "webp": "image/webp",
    "doc": "application/msword", "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "rtf": "application/rtf", "odt": "application/vnd.oasis.opendocument.text", "xls": "application/vnd.ms-excel",
    "xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "ods": "application/vnd.oasis.opendocument.spreadsheet", "ppt": "application/vnd.ms-powerpoint",
    "pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "odp": "application/vnd.oasis.opendocument.presentation",
    "psd": "image/vnd.adobe.photoshop",
}

# Shared list for file menus and the signed-in user's file associations.
MEDIA = {
    "mp4": "video/mp4", "mkv": "video/x-matroska", "avi": "video/x-msvideo",
    "mp3": "audio/mpeg", "wav": "audio/x-wav", "flac": "audio/flac", "ogg": "audio/ogg",
    "webm": "video/webm", "mov": "video/quicktime", "m4v": "video/mp4",
    "mpg": "video/mpeg", "mpeg": "video/mpeg", "wmv": "video/x-ms-wmv",
    "ogv": "video/ogg", "m4a": "audio/mp4", "aac": "audio/aac", "opus": "audio/ogg",
    "oga": "audio/ogg", "wma": "audio/x-ms-wma",
}
TYPES.update(MEDIA)
