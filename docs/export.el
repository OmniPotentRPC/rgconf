;;; -*- lexical-binding: t; -*-
;; Copyright 2023--present rgconf developers
;;
;; Export every Org-mode page under docs/orgmode to reStructuredText under
;; docs/source using GNU ELPA Org (>= 9.7) and MELPA ox-rst.
;; Ubuntu's Emacs 29 ships Org 9.6, which lacks org-element-type-p required by
;; ox-rst, so upgrade the built-in Org package first when needed.

(require 'package)
(add-to-list 'package-archives '("gnu" . "https://elpa.gnu.org/packages/") t)
(add-to-list 'package-archives '("melpa" . "https://melpa.org/packages/") t)
(setq package-install-upgrade-built-in t)
(package-initialize)

(defconst rgconf-min-org-version '(9 7))
(unless (package-installed-p 'org rgconf-min-org-version)
  (package-refresh-contents)
  (let ((desc (cadr (assq 'org package-archive-contents))))
    (unless (and desc
                 (version-list-<= rgconf-min-org-version
                                  (package-desc-version desc)))
      (error "No Org release >= 9.7 in the package archives"))
    (package-install desc)))

(unless (package-installed-p 'ox-rst)
  (unless package-archive-contents
    (package-refresh-contents))
  (package-install 'ox-rst))

(require 'ox-rst)
;; The default author is the full name of the account that exports, and its line
;; comes before the `:orphan:' of home.org, which counts only at the top of a page.
(setq org-export-with-author nil
      org-export-with-toc nil
      org-export-with-section-numbers nil
      org-export-with-sub-superscripts '{})

;; Use anonymous reStructuredText hyperlinks (`label <url>`__) for external
;; links so repeated labels (e.g. multiple crates.io rows in stats.org) never
;; trigger docutils "Duplicate explicit target name" warnings under -W.
(defun rgconf-rst-anonymous-external-links (text backend _info)
  (if (and (org-export-derived-backend-p backend 'rst)
           (string-match-p "<https?://" text))
      (replace-regexp-in-string ">`_" ">`__" text t t)
    text))
(add-to-list 'org-export-filter-link-functions #'rgconf-rst-anonymous-external-links)

(unless (fboundp 'org-element-type-p)
  (error "org-element-type-p is missing from Org %s (%s)"
         (org-version)
         (locate-library "org")))

(message "Exporting rgconf docs with %s" (org-version nil t))

(let* ((docs (file-name-directory (or load-file-name buffer-file-name)))
       (source (expand-file-name "orgmode" docs))
       (output (expand-file-name "source" docs)))
  (dolist (file (sort (directory-files-recursively source "\\.org$") #'string<))
    (let* ((relative (file-relative-name file source))
           (destination (expand-file-name
                         (concat (file-name-sans-extension relative) ".rst")
                         output)))
      (with-current-buffer (find-file-noselect file)
        (make-directory (file-name-directory destination) t)
        (org-export-to-file 'rst destination)
        (message "exported %s" relative)))))
