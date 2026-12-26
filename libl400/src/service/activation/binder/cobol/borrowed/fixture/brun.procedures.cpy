*> Generated paragraphs; main flow must return before this COPY.
BRUN-CHECK.
    MOVE 0 TO BRUN-STATUS
    IF BRUN-SCHEMA NOT = BRUN-EXPECTED-SCHEMA
        MOVE 5 TO BRUN-STATUS
    END-IF.
BRUN-INIT.
    MOVE LOW-VALUES TO BRUN-RECORD
    MOVE BRUN-EXPECTED-SCHEMA TO BRUN-SCHEMA
    MOVE 0 TO BRUN-STATUS BRUN-LENGTH
    MOVE LOW-VALUES TO BRUN-VALUE.
BRUN-GET-P0.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        COMPUTE BRUN-LENGTH =
            FUNCTION ORD(BRUN-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRUN-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF BRUN-LENGTH > BRUN-F-P0-WIDTH
            MOVE 5 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-F-P0-WIDTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-F-P0-TEXT(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-INDEX <= BRUN-LENGTH
                    IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                ELSE
                    IF BRUN-OCTET NOT = 0
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-VALUE
                IF BRUN-LENGTH > 0
                    MOVE BRUN-F-P0-TEXT(1:BRUN-LENGTH)
                        TO BRUN-VALUE(1:BRUN-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRUN-SET-P0.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        IF BRUN-LENGTH > BRUN-F-P0-WIDTH
            MOVE 4 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-LENGTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-VALUE(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                    MOVE 5 TO BRUN-STATUS
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-F-P0-TEXT
                IF BRUN-LENGTH > 0
                    MOVE BRUN-VALUE(1:BRUN-LENGTH)
                        TO BRUN-F-P0-TEXT(1:BRUN-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRUN-LENGTH, 256) + 1)
                    TO BRUN-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRUN-LENGTH / 256) + 1)
                    TO BRUN-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
BRUN-GET-P1.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        COMPUTE BRUN-LENGTH =
            FUNCTION ORD(BRUN-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRUN-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF BRUN-LENGTH > BRUN-F-P1-WIDTH
            MOVE 5 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-F-P1-WIDTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-F-P1-TEXT(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-INDEX <= BRUN-LENGTH
                    IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                ELSE
                    IF BRUN-OCTET NOT = 0
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-VALUE
                IF BRUN-LENGTH > 0
                    MOVE BRUN-F-P1-TEXT(1:BRUN-LENGTH)
                        TO BRUN-VALUE(1:BRUN-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRUN-SET-P1.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        IF BRUN-LENGTH > BRUN-F-P1-WIDTH
            MOVE 4 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-LENGTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-VALUE(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                    MOVE 5 TO BRUN-STATUS
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-F-P1-TEXT
                IF BRUN-LENGTH > 0
                    MOVE BRUN-VALUE(1:BRUN-LENGTH)
                        TO BRUN-F-P1-TEXT(1:BRUN-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRUN-LENGTH, 256) + 1)
                    TO BRUN-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRUN-LENGTH / 256) + 1)
                    TO BRUN-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
BRUN-GET-P2.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        COMPUTE BRUN-LENGTH =
            FUNCTION ORD(BRUN-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRUN-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF BRUN-LENGTH > BRUN-F-P2-WIDTH
            MOVE 5 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-F-P2-WIDTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-F-P2-TEXT(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-INDEX <= BRUN-LENGTH
                    IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                ELSE
                    IF BRUN-OCTET NOT = 0
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-VALUE
                IF BRUN-LENGTH > 0
                    MOVE BRUN-F-P2-TEXT(1:BRUN-LENGTH)
                        TO BRUN-VALUE(1:BRUN-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRUN-SET-P2.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        IF BRUN-LENGTH > BRUN-F-P2-WIDTH
            MOVE 4 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-LENGTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-VALUE(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                    MOVE 5 TO BRUN-STATUS
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-F-P2-TEXT
                IF BRUN-LENGTH > 0
                    MOVE BRUN-VALUE(1:BRUN-LENGTH)
                        TO BRUN-F-P2-TEXT(1:BRUN-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRUN-LENGTH, 256) + 1)
                    TO BRUN-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRUN-LENGTH / 256) + 1)
                    TO BRUN-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
BRUN-GET-P3.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        COMPUTE BRUN-LENGTH =
            FUNCTION ORD(BRUN-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRUN-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF BRUN-LENGTH > BRUN-F-P3-WIDTH
            MOVE 5 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-F-P3-WIDTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-F-P3-TEXT(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-INDEX <= BRUN-LENGTH
                    IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                ELSE
                    IF BRUN-OCTET NOT = 0
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-VALUE
                IF BRUN-LENGTH > 0
                    MOVE BRUN-F-P3-TEXT(1:BRUN-LENGTH)
                        TO BRUN-VALUE(1:BRUN-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRUN-SET-P3.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        IF BRUN-LENGTH > BRUN-F-P3-WIDTH
            MOVE 4 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-LENGTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-VALUE(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                    MOVE 5 TO BRUN-STATUS
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-F-P3-TEXT
                IF BRUN-LENGTH > 0
                    MOVE BRUN-VALUE(1:BRUN-LENGTH)
                        TO BRUN-F-P3-TEXT(1:BRUN-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRUN-LENGTH, 256) + 1)
                    TO BRUN-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRUN-LENGTH / 256) + 1)
                    TO BRUN-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
BRUN-GET-RESULT.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        COMPUTE BRUN-LENGTH =
            FUNCTION ORD(BRUN-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BRUN-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF BRUN-LENGTH > BRUN-F-RESULT-WIDTH
            MOVE 5 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-F-RESULT-WIDTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-F-RESULT-TEXT(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-INDEX <= BRUN-LENGTH
                    IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                ELSE
                    IF BRUN-OCTET NOT = 0
                        MOVE 5 TO BRUN-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-VALUE
                IF BRUN-LENGTH > 0
                    MOVE BRUN-F-RESULT-TEXT(1:BRUN-LENGTH)
                        TO BRUN-VALUE(1:BRUN-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BRUN-SET-RESULT.
    PERFORM BRUN-CHECK
    IF BRUN-STATUS = 0
        IF BRUN-LENGTH > BRUN-F-RESULT-WIDTH
            MOVE 4 TO BRUN-STATUS
        ELSE
            PERFORM VARYING BRUN-INDEX FROM 1 BY 1
                UNTIL BRUN-INDEX > BRUN-LENGTH
                    OR BRUN-STATUS NOT = 0
                COMPUTE BRUN-OCTET =
                    FUNCTION ORD(BRUN-VALUE(BRUN-INDEX:1)) - 1
                END-COMPUTE
                IF BRUN-OCTET < 32 OR BRUN-OCTET > 126
                    MOVE 5 TO BRUN-STATUS
                END-IF
            END-PERFORM
            IF BRUN-STATUS = 0
                MOVE LOW-VALUES TO BRUN-F-RESULT-TEXT
                IF BRUN-LENGTH > 0
                    MOVE BRUN-VALUE(1:BRUN-LENGTH)
                        TO BRUN-F-RESULT-TEXT(1:BRUN-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BRUN-LENGTH, 256) + 1)
                    TO BRUN-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BRUN-LENGTH / 256) + 1)
                    TO BRUN-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

BRUN-FRAME-INIT.
    MOVE BRUN-EXPECTED-CONTRACT TO BRUN-CONTRACT
    PERFORM BRUN-INIT.
BRUN-WORK.
    CALL STATIC "l400_service_cobol_borrowed_work_v1"
        USING BY REFERENCE BRUN-HOST BRUN-WORK-UNITS
        RETURNING BRUN-STATUS
    END-CALL.
