import QtQuick 2.0
import calamares.slideshow 1.0

Presentation {
    id: presentation

    property int slideCount: 5

    function nextSlide() {
        presentation.goToNextSlide();
    }

    Timer {
        id: advanceTimer
        interval: 9000
        running: presentation.activatedInCalamares
        repeat: true
        onTriggered: nextSlide()
    }

    // Slayt 1: Ankora Linux 5.2 (Debian)
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#13141b"

            Image {
                anchors.fill: parent
                source: "slide-1.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.14
            }

            Rectangle {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 860)
                height: Math.min(parent.height - 48, 460)
                radius: 20
                color: "#1b1c26"
                border.color: "#2c2e3f"
                border.width: 1

                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.top: parent.top
                    anchors.topMargin: 36
                    width: parent.width * 0.43
                    spacing: 14

                    Image {
                        source: "logo.png"
                        width: 44
                        height: 44
                        fillMode: Image.PreserveAspectFit
                    }

                    Text {
                        text: "Ankora Linux 5.2 kuruluyor"
                        color: "#f5f6fa"
                        font.pixelSize: 24
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Debian 13 ve Linux 6.12 çekirdeği diskinize yerleştiriliyor. Kurulum tamamlandığında masaüstünüz doğrudan kullanıma hazır olur."
                        color: "#cbd5e1"
                        font.pixelSize: 14
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Dosyalarınız ve sistem bölümleri Btrfs alt birimleriyle düzenli biçimde yapılandırılır."
                        color: "#9597b6"
                        font.pixelSize: 13
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }
                }

                Column {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width * 0.46
                    spacing: 12

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#242533"
                        border.color: "#2563eb"
                        border.width: 2

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: badge1.left
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Düşük bellek tüketimi"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "ZRAM sıkıştırması ve earlyoom koruması 2 GB RAM'li cihazlarda bile akıcı çalışır."
                                color: "#a3a6be"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }

                        Rectangle {
                            id: badge1
                            width: 22
                            height: 22
                            radius: 11
                            color: "#2563eb"
                            anchors.right: parent.right
                            anchors.rightMargin: 18
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                anchors.centerIn: parent
                                text: "\u2713"
                                color: "#ffffff"
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }
                    }

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#171822"
                        border.color: "#2c2e3f"
                        border.width: 1

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: parent.right
                            anchors.rightMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "UEFI ve Btrfs hazır"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Güncelleme öncesi otomatik anlık görüntülerle sisteminizi güvenle korursunuz."
                                color: "#9597b6"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }
                    }
                }

                Row {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 24
                    spacing: 8

                    Repeater {
                        model: presentation.slideCount
                        Rectangle {
                            width: index === 0 ? 24 : 8
                            height: 8
                            radius: 4
                            color: index === 0 ? "#2563eb" : "#32354a"
                        }
                    }
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 22
                    text: "1 / 5"
                    color: "#9597b6"
                    font.pixelSize: 12
                }
            }
        }
    }

    // Slayt 2: AyazDE çalışma alanı
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#13141b"

            Image {
                anchors.fill: parent
                source: "slide-2.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.14
            }

            Rectangle {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 860)
                height: Math.min(parent.height - 48, 460)
                radius: 20
                color: "#1b1c26"
                border.color: "#2c2e3f"
                border.width: 1

                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.top: parent.top
                    anchors.topMargin: 36
                    width: parent.width * 0.43
                    spacing: 14

                    Image {
                        source: "logo.png"
                        width: 44
                        height: 44
                        fillMode: Image.PreserveAspectFit
                    }

                    Text {
                        text: "AyazDE ile sakin çalışma alanı"
                        color: "#f5f6fa"
                        font.pixelSize: 24
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Arduvaz, Bakır, Bostan, Cıvata ve Kıyı yüzleri arasında tek tıkla geçiş yapabilirsiniz."
                        color: "#cbd5e1"
                        font.pixelSize: 14
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Üstteki Dinamik Ada ve Alt+Space ile açılan Komut Merkezi aradığınız ayara hemen ulaşmanızı sağlar."
                        color: "#9597b6"
                        font.pixelSize: 13
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }
                }

                Column {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width * 0.46
                    spacing: 12

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#242533"
                        border.color: "#2563eb"
                        border.width: 2

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: badge2.left
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Beş farklı masaüstü yüzü"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Aydınlık veya koyu modda çalışma düzeninizi donanımı yormadan seçin."
                                color: "#a3a6be"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }

                        Rectangle {
                            id: badge2
                            width: 22
                            height: 22
                            radius: 11
                            color: "#2563eb"
                            anchors.right: parent.right
                            anchors.rightMargin: 18
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                anchors.centerIn: parent
                                text: "\u2713"
                                color: "#ffffff"
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }
                    }

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#171822"
                        border.color: "#2c2e3f"
                        border.width: 1

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: parent.right
                            anchors.rightMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Bölünmüş pencere yerleşimi"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Snap Layouts ve birleşik Alt+Tab ile pencerelerinizi tek tuşla hizalayın."
                                color: "#9597b6"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }
                    }
                }

                Row {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 24
                    spacing: 8

                    Repeater {
                        model: presentation.slideCount
                        Rectangle {
                            width: index === 1 ? 24 : 8
                            height: 8
                            radius: 4
                            color: index === 1 ? "#2563eb" : "#32354a"
                        }
                    }
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 22
                    text: "2 / 5"
                    color: "#9597b6"
                    font.pixelSize: 12
                }
            }
        }
    }

    // Slayt 3: Yazılım Merkezi ve Ankora AI
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#13141b"

            Image {
                anchors.fill: parent
                source: "slide-3.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.14
            }

            Rectangle {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 860)
                height: Math.min(parent.height - 48, 460)
                radius: 20
                color: "#1b1c26"
                border.color: "#2c2e3f"
                border.width: 1

                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.top: parent.top
                    anchors.topMargin: 36
                    width: parent.width * 0.43
                    spacing: 14

                    Image {
                        source: "logo.png"
                        width: 44
                        height: 44
                        fillMode: Image.PreserveAspectFit
                    }

                    Text {
                        text: "Yazılım Merkezi tek çatı altında"
                        color: "#f5f6fa"
                        font.pixelSize: 24
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Debian depolarındaki paketler ve Flathub uygulamaları aynı mağazada toplanır."
                        color: "#cbd5e1"
                        font.pixelSize: 14
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Uçbirim açmadan tarayıcı, ofis, geliştirme ve multimedya yazılımlarını kurabilirsiniz."
                        color: "#9597b6"
                        font.pixelSize: 13
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }
                }

                Column {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width * 0.46
                    spacing: 12

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#242533"
                        border.color: "#2563eb"
                        border.width: 2

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: badge3.left
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "APT ve Flatpak bir arada"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Sistem paketleri ile güncel Flatpak uygulamaları tek listede sunulur."
                                color: "#a3a6be"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }

                        Rectangle {
                            id: badge3
                            width: 22
                            height: 22
                            radius: 11
                            color: "#2563eb"
                            anchors.right: parent.right
                            anchors.rightMargin: 18
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                anchors.centerIn: parent
                                text: "\u2713"
                                color: "#ffffff"
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }
                    }

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#171822"
                        border.color: "#2c2e3f"
                        border.width: 1

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: parent.right
                            anchors.rightMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Ankora AI yardımcısı"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Görev çubuğundan açılan asistanla ayarları ve teknik soruları hızlıca çözün."
                                color: "#9597b6"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }
                    }
                }

                Row {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 24
                    spacing: 8

                    Repeater {
                        model: presentation.slideCount
                        Rectangle {
                            width: index === 2 ? 24 : 8
                            height: 8
                            radius: 4
                            color: index === 2 ? "#2563eb" : "#32354a"
                        }
                    }
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 22
                    text: "3 / 5"
                    color: "#9597b6"
                    font.pixelSize: 12
                }
            }
        }
    }

    // Slayt 4: Okul, geliştirme ve günlük işler
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#13141b"

            Image {
                anchors.fill: parent
                source: "slide-4.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.14
            }

            Rectangle {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 860)
                height: Math.min(parent.height - 48, 460)
                radius: 20
                color: "#1b1c26"
                border.color: "#2c2e3f"
                border.width: 1

                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.top: parent.top
                    anchors.topMargin: 36
                    width: parent.width * 0.43
                    spacing: 14

                    Image {
                        source: "logo.png"
                        width: 44
                        height: 44
                        fillMode: Image.PreserveAspectFit
                    }

                    Text {
                        text: "Okul, geliştirme ve günlük işler"
                        color: "#f5f6fa"
                        font.pixelSize: 24
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Eski dizüstü bilgisayarlardan FATİH etkileşimli tahtalara kadar geniş donanım uyumu hedeflenir."
                        color: "#cbd5e1"
                        font.pixelSize: 14
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Dokunmatik sürücüler, çoklu monitör haritası ve USB disk yönetimi kurulumla birlikte gelir."
                        color: "#9597b6"
                        font.pixelSize: 13
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }
                }

                Column {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width * 0.46
                    spacing: 12

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#242533"
                        border.color: "#2563eb"
                        border.width: 2

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: badge4.left
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Etkileşimli tahta desteği"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "eta-touchdrv dokunmatik altyapısı ve 44 px dokunmatik hedefler hazırdır."
                                color: "#a3a6be"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }

                        Rectangle {
                            id: badge4
                            width: 22
                            height: 22
                            radius: 11
                            color: "#2563eb"
                            anchors.right: parent.right
                            anchors.rightMargin: 18
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                anchors.centerIn: parent
                                text: "\u2713"
                                color: "#ffffff"
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }
                    }

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#171822"
                        border.color: "#2c2e3f"
                        border.width: 1

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: parent.right
                            anchors.rightMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Çoklu ekran kontrolü"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Harici monitör yerleşimini 15 saniyelik geri alma güvencesiyle düzenleyin."
                                color: "#9597b6"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }
                    }
                }

                Row {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 24
                    spacing: 8

                    Repeater {
                        model: presentation.slideCount
                        Rectangle {
                            width: index === 3 ? 24 : 8
                            height: 8
                            radius: 4
                            color: index === 3 ? "#2563eb" : "#32354a"
                        }
                    }
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 22
                    text: "4 / 5"
                    color: "#9597b6"
                    font.pixelSize: 12
                }
            }
        }
    }

    // Slayt 5: Varsayılan güvenlik ve kontrol
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#13141b"

            Image {
                anchors.fill: parent
                source: "slide-5.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.14
            }

            Rectangle {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 860)
                height: Math.min(parent.height - 48, 460)
                radius: 20
                color: "#1b1c26"
                border.color: "#2c2e3f"
                border.width: 1

                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.top: parent.top
                    anchors.topMargin: 36
                    width: parent.width * 0.43
                    spacing: 14

                    Image {
                        source: "logo.png"
                        width: 44
                        height: 44
                        fillMode: Image.PreserveAspectFit
                    }

                    Text {
                        text: "Varsayılan güvenlik ve kontrol"
                        color: "#f5f6fa"
                        font.pixelSize: 24
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Gelen bağlantıları kapatan güvenlik duvarı ve kabuksuz parola doğrulaması kutudan çıktığı anda devrededir."
                        color: "#cbd5e1"
                        font.pixelSize: 14
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }

                    Text {
                        text: "Telemetri veya zorunlu bulut hesabı olmadan tüm kontrol kendi bilgisayarınızda kalır."
                        color: "#9597b6"
                        font.pixelSize: 13
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                        width: parent.width
                    }
                }

                Column {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width * 0.46
                    spacing: 12

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#242533"
                        border.color: "#2563eb"
                        border.width: 2

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: badge5.left
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "ufw ve unix_chkpwd"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Sistem güvenlik duvarı etkin gelir, yerel girişler doğrudan sistemden doğrulanır."
                                color: "#a3a6be"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }

                        Rectangle {
                            id: badge5
                            width: 22
                            height: 22
                            radius: 11
                            color: "#2563eb"
                            anchors.right: parent.right
                            anchors.rightMargin: 18
                            anchors.verticalCenter: parent.verticalCenter

                            Text {
                                anchors.centerIn: parent
                                text: "\u2713"
                                color: "#ffffff"
                                font.pixelSize: 12
                                font.weight: Font.Bold
                            }
                        }
                    }

                    Rectangle {
                        width: parent.width
                        height: 112
                        radius: 16
                        color: "#171822"
                        border.color: "#2c2e3f"
                        border.width: 1

                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.right: parent.right
                            anchors.rightMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6

                            Text {
                                text: "Yerel ve bağımsız"
                                color: "#f5f6fa"
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }

                            Text {
                                text: "Çevrimdışı çalışır, yalnızca sizin onayladığınız güncellemeleri uygular."
                                color: "#9597b6"
                                font.pixelSize: 13
                                lineHeight: 1.35
                                wrapMode: Text.WordWrap
                                width: parent.width
                            }
                        }
                    }
                }

                Row {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 24
                    spacing: 8

                    Repeater {
                        model: presentation.slideCount
                        Rectangle {
                            width: index === 4 ? 24 : 8
                            height: 8
                            radius: 4
                            color: index === 4 ? "#2563eb" : "#32354a"
                        }
                    }
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 36
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 22
                    text: "5 / 5"
                    color: "#9597b6"
                    font.pixelSize: 12
                }
            }
        }
    }
}
